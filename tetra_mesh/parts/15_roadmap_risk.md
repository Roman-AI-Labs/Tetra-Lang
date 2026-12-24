## 42. Development Milestones

### 42.1 Milestone Principles

Each milestone is defined by observable, testable exit criteria. A milestone is
not complete until the workspace builds cleanly, its tests pass, and any
environment-dependent verification gap is recorded explicitly rather than
claimed as complete. Hardware-only checks (physical Android device, USB ADB
forward, on-device Gradle/NDK build) are tracked separately from host-side
verification and are never fabricated.

### 42.2 Milestone Definitions

| Milestone | Scope | Exit Criteria |
|-----------|-------|---------------|
| **M1 — Core Foundation** | Workspace, core data models (Section 35), phase engine and transition validation (Section 04) | Core crate builds; phase transition tests pass; model types shared by all layers |
| **M2 — Native Runtime** | Layer D executor, compiled-in allowlist (Section 8.3), deterministic operations, resource budgets, security broker, recovery manager, audit trail (Sections 05, 33, 35, 36) | Deterministic outputs with BLAKE3 checksums; budget enforcement tests; recovery/audit tests pass |
| **M3 — TMP Codec & Framing** | TMP message types, MessagePack codec with optional zlib, 4-byte length-prefixed framing (Section 14), transport trait wiring | Codec/framing round-trip tests; malformed input rejected without panic |
| **M4 — PhaseLink Scheduler** | Worker registry, capability broker, cost model and thresholds, workload registry with integrity hash, bounded priority queue, retry policy (Sections 05–08) | Cost-model, capability, queue, retry and registry tests pass; clippy clean |
| **M5 — Wi-Fi Transport** | mDNS discovery (`_tetramesh._tcp.local.`), TCP + TLS 1.3 connection path, discovery timeout and manual-IP fallback (Section 12) | Discovery/transport unit tests; optional multicast integration test documents sandbox limitations |
| **M6 — Desktop App & PhaseLink Dashboard** | Tauri backend command surface, dashboard data model, React/TypeScript components, 10 Hz polling hook, tray model (Sections 24–31) | Backend tests pass; frontend types mirror Rust model; UI renders explicit Unknown for unmeasured values |
| **M7 — Android App & Shizuku** | Native worker backend, JNI bridge, Shizuku PermissionBridge modes/lifecycle/audit, Android resource guards, Kotlin Compose screens (Sections 15–22) | Host-side Rust tests pass; Kotlin sources mirror JNI contract; NDK/Gradle build deferred if toolchain absent |
| **M8 — End-to-End MVP** | Device identity and certificate pinning, QR pairing payload, mutual TLS + TMP session, desktop coordinator remote dispatch, Android TLS/TMP worker listener, USB ADB-forward path, measured speedup (Sections 10–11, 31, 36) | Real-TLS loopback E2E test: two-way QR pairing → capability negotiation → remote `matrix_mul` → checksum verification → measured speedup; unpinned peer rejected |
| **M9 — Security Hardening** | TMP replay/sequence binding, bounded codec/decompression, pairing structural validation and revocation, worker resource budgets, mutual-auth enforcement (Sections 14, 33, 36) | Replay/gap/version rejection tests; zip-bomb rejection; revocation E2E; budget enforcement tests |
| **M10 — Advanced Workloads** | `tensor_reshape`, `tensor_slice`, `normalize_minmax`, `normalize_zscore`, `tensor_normalize`, `image_resize`, `image_filter` with deterministic formats and registry entries (Sections 08–09) | Operation tests (valid/invalid/non-finite inputs); registry allowlist completeness; clippy clean |
| **M11 — TetraKernel Integration** | Optional dynamic loading of `libtetrakernel` via `dlopen`, version/ABI verification, kill-switch, safe wrappers for arena/ring/memo/coalesce/batch/telemetry, AVX2 detection, software fallback, deterministic memoisation (Section 23) | Real-library load tests when present; fallback equivalence tests; Android capability reporting |
| **M12 — Advanced PhaseLink Dashboard & Tetra-Lang Integration** | Real procfs telemetry, recovery history panel, connection revocation UI, workload input encoding, responsive CSS, live fold-handle counts, build-time compilation of `resources/tetramesh_tetra_phase.tetra` through the unmodified Tetra-Lang compiler with checked `TetraPhaseRuntime` wrappers (Sections 04.8, 26–31) | Parser/typechecker/codegen build integration; generated phase/fold/superpose tests; desktop and Android job paths use phase-bound handles; architecture Revision 2.10 recorded |
| **M13 — AI Preprocessing Workloads** | Deterministic `image_to_tensor` and `tokenize_text` operations (Section 9.2), resource profiles, registry entries, validation and tests | Outputs deterministic and checksum-stable; malformed inputs rejected; registry/allowlist updated; workspace tests/clippy clean |
| **M14 — Adaptive Scheduling, Transport & Augmentation** | `augment_image` and `batch_pad` workloads (Section 9.2); historical performance feedback and predictive placement in PhaseLink (Section 6.5); real transport selection/failover/health state and dashboard failover visibility (Sections 10, 32) | Measured-outcome feedback tests; adaptive placement improves/updates estimates deterministically; transport failover/health tests; new workloads tested |
| **M15 — Multi-Device Expansion** | Star topology with one coordinator and up to 8 workers (Section 34), multi-worker candidate scoring, distribution strategies (`BestWorker`, `RoundRobin`, `LeastLoaded`, `DataLocal`), multi-device dashboard state, multi-worker E2E test | Multiple real-TLS workers paired/connected simultaneously; distribution strategy tests; dashboard aggregates reflect all workers |
| **M16 — Release Hardening & Packaging** | Benchmark harness, fuzz/property regression targets, CI workflow definitions, build scripts, desktop bundle configuration, Android Gradle/NDK build path, dependency audit gate (Sections 38–41) | Host benchmark harness produces measured results; fuzz/property tests pass; CI config checked; packaging/audit gates either run or are recorded as environment blockers |
| **M18+ — Future Transport** | Consumer USB (non-ADB) transport, full BLE/GATT mesh cluster formation, additional advanced transports (Sections 11.5, 13) | Deferred; requires platform-specific validation on physical hardware |

### 42.3 Packaging and Distribution

- **Desktop:** Tauri 2.x shell bundling per `desktop/src-tauri/tauri.conf.json` — `.msi`/`.exe` on Windows, `.AppImage`/`.deb` on Linux (M16).
- **Android:** `cargo ndk` cross-compilation of `libtetramesh.so` (ARM64) plus Gradle `assembleRelease` APK/AAB (M16; requires Android SDK/NDK).
- **Rust workspace:** `cargo build --release --workspace` produces the shared runtime crates and backend binaries.

### 42.4 Verification Gates

1. `cargo build --workspace` clean.
2. `cargo test --workspace` all green (unit + integration/E2E where host-runnable).
3. `cargo clippy --workspace --all-targets` clean for TetraMesh crates.
4. Security/registry integrity tests pass.
5. Documentation validation (Section 45) passes.
6. Environment blockers recorded in the project blocker log with mitigation.

### 42.5 Milestone Dependency Graph

```
M1 Core Foundation
 ├── M2 Native Runtime ── M3 TMP Codec/Framing
 │        │
 │        ├── M4 PhaseLink Scheduler ── M10 Advanced Workloads ── M13 AI Preprocessing
 │        │                                  └── M14 Augmentation/Batching
 │        ├── M5 Wi-Fi Transport
 │        ├── M7 Android App & Shizuku
 │        └── M11 TetraKernel Integration ── M16 Benchmark/Fuzz/CI
 ├── M6 Desktop App & Dashboard ── M12 Advanced Dashboard & Tetra-Lang
 │        └── M15 Multi-Device Expansion
 └── M8 End-to-End MVP ── M9 Security Hardening ── M14 Adaptive Scheduler/Transport
                                                      └── M16 Release Hardening
```

Hardware-dependent verification (physical Android/ADB/NDK, target-hardware
transport benchmarks) is a manual gate layered on top of M8/M16 rather than a
separate implementation milestone.

### 42.6 Implementation Status Matrix (Revision 2.16)

| Milestone | Host-side implementation | Host-side verification | Environment-gated remainder |
|-----------|--------------------------|------------------------|-----------------------------|
| M1–M7 | Complete | Workspace tests pass | On-device Android build/UI run |
| M8–M9 | Complete | Real-TLS loopback E2E, revocation, replay/budget tests | Physical USB/Wi-Fi device run |
| M10–M11 | Complete | Workload tests; real TetraKernel load/ABI layout tests | Target-hardware kernel acceleration benchmarks |
| M12 | Complete | Procfs/dashboard tests; generated Tetra-Lang phase/fold/superpose tests | Desktop npm bundle build |
| M13–M14 | Complete | Workload, adaptive placement, transport failover tests | Target-hardware transport benchmarks |
| M15 | Complete | Candidate scoring, distribution strategies, two-worker real-TLS E2E | Physical multi-device Wi-Fi/USB matrix |
| M16 | Complete host-side | Benchmark harness (full host suite), fuzz corpus 10,000 iterations, CI/scripts | `cargo-audit`, Android Gradle/NDK, desktop bundle, target-hardware suite |
| Tetra-Lang P1–P6 | Applied after acceptance | Compiler/codegen tests + standalone `rustc` compile tests + TetraMesh generated transition tests | P7 optional diagnostics |
| Desktop integration | Complete | Launcher API/job/kernel smoke test; desktop entry validation; installed icon | None (user-level install completed) |

### 42.7 Definition of Done

A milestone or deliverable is **Done** only when:

1. Code and documentation are present in the repository (no placeholders that
   silently fake functionality).
2. `cargo build --workspace`, `cargo test --workspace`, and TetraMesh crate
   clippy are clean, or any pre-existing external failures are explicitly
   separated and documented.
3. Security-relevant behavior has tests (replay rejection, pinning, budgets,
   bounded decoding, token-gated localhost launcher).
4. Honesty constraints hold: measured values are labelled measured; unknown
   values remain `Unknown`/`None`; fold is opacity not encryption; no physical
   4D/quantum claims.
5. Architecture changes are additive with verified backups and a revision entry.
6. Environment blockers are recorded with mitigation rather than claimed done.

---

## 43. Future Research

1. **Multi-coordinator sessions:** multiple coordinators sharing a worker pool with conflict-free job ownership, distributed phase coordination, and quorum-based scheduling (explicitly outside the MVP star topology).
2. **Learned / predictive placement:** workload-specific cost models and adaptive placement learned from historical measured outcomes (M14 establishes the deterministic feedback substrate; ML models are future work).
3. **Consumer USB transport:** non-ADB USB bulk/interrupt transfers for environments without ADB authorization (M18+).
4. **Full Bluetooth mesh clustering:** multi-hop GATT mesh routing, cluster formation and broadcast optimisations beyond the current single-link model.
5. **Hardware-backed identity:** Android Keystore / platform secure enclave storage for device private keys and attestation of peer devices.
6. **Secure memory handling:** zeroisation of plaintext job buffers after verification and hardened key lifecycle management.
7. **Cross-platform CI matrix:** Windows and macOS runners in addition to Linux; reproducible Android NDK builds.
8. **Privacy-preserving telemetry research:** aggregate performance analytics without transmitting device-identifying or private data.
9. **Formal verification of scheduler invariants:** machine-checked starvation-freedom, bounded-queue and retry-budget properties.
10. **Phase-bound opaque handle protocols:** richer use of the Tetra-Lang phase subset as the compiler matures, while preserving the honest distinction between phase opacity and cryptography.

### 43.1 Evaluation Criteria for Research Tracks

Each future track should be evaluated against: (a) security impact and threat
model fit, (b) determinism/verifiability, (c) portability across desktop and
Android, (d) measurable benefit on target hardware, (e) maintenance cost in the
TetraMesh and Tetra-Lang/TetraKernel ecosystems, and (f) whether it preserves
the honest boundaries in Section 4.1 and Section 45.3.

### 43.2 Research Tracks and Entry Conditions

| Track | Entry condition | Prototype location |
|-------|-----------------|--------------------|
| Multi-coordinator | Session ownership protocol and conflict-free job IDs designed | Separate research branch |
| Learned placement | Sufficient measured history corpus from M14 model | `tetramesh-scheduler` feature-gated module |
| Consumer USB | OS-native USB APIs validated on desktop and Android | `tetramesh-transport` new backend |
| Bluetooth mesh clustering | Multi-hop routing/GATT experiments validated on hardware | `tetramesh-transport` research module |
| Hardware-backed identity | Platform keystore APIs available and audited | `tetramesh-transport` identity backend |
| Secure memory zeroisation | Portable zeroisation strategy for job buffers | `tetramesh-runtime` memory module |

---

## 44. Architecture Decision Records

The following records capture the decisions implemented in this repository. Implementation-level decisions are also maintained in `AGENT_DECISIONS.md`.

| ADR | Decision | Rationale |
|-----|----------|-----------|
| **ADR-001** | Strict six-layer separation (A–F) with typed interfaces | Isolates orchestration, scheduling, transport, runtime, security and UI; allows co-located desktop and split Android processes |
| **ADR-002** | TLS 1.3 mutual authentication on all network transports | Prevents passive sniffing and MITM; USB-over-ADB is treated as untrusted TCP |
| **ADR-003** | Mutual authentication is mandatory on both client and server sides | Server-only auth contradicts the peer-to-peer trust model; both sides present certificates |
| **ADR-004** | QR pairing payload carries the full self-signed certificate DER plus fingerprint | Enables self-contained, tamper-evident pinning without a CA |
| **ADR-005** | No CA hierarchy; exact SHA-256 certificate pinning | Self-signed end-entity certs make CA chain validation semantically wrong; pinning gives exact trust |
| **ADR-006** | TMP over TLS for remote dispatch; no new transport protocol | Reuses the defined TMP message vocabulary and framing |
| **ADR-007** | Worker role lives in Android crate; coordinator in desktop crate | Matches deployment split while sharing the runtime executor |
| **ADR-008** | Workload registry compiled into the binary as the allowlist | Prevents runtime tampering and arbitrary remote code execution |
| **ADR-013** | **Native Tetra-Lang Integration Strategy** — compile `resources/tetramesh_tetra_phase.tetra` at build time through the Tetra-Lang parser/typechecker/Rust codegen, wrap generated code in checked `TetraPhaseRuntime` interfaces, use generated lifecycle transitions, phase-bound fold/unfold handles, and labeled superpose, while keeping Rust as the security/scheduling/transport runtime and preserving Rust fallbacks | Genuine compiler-supported phase semantics provide lifecycle and orchestration value without rewriting the mature Rust foundation; fold opacity is not encryption and TLS 1.3 remains the security boundary; generated code stays separated from handwritten source and is reproducible from the `.tetra` source |
| **ADR-M8-01** | Deterministic little-endian binary formats for linear algebra, hashing and compression | Cross-platform determinism, checksum verification and schema validation |
| **ADR-M8-02** | QR payload includes certificate DER; fingerprint verified before pinning | Self-contained pairing with tamper evidence |
| **ADR-M8-03** | Reuse TMP message vocabulary over mutual-TLS framed stream | No protocol duplication; USB and Wi-Fi share one path |
| **ADR-M8-04** | Worker network role in `tetramesh-android`; coordinator in `tetramesh-desktop` | Matches layer ownership and E2E harness |
| **ADR-M8-05** | Measured speedup only (`local_wall_ms / distributed_wall_ms`) | Section 1.6/38.7 honesty requirement; no estimates recorded as measurements |
| **ADR-M8-06** | Execution mode carried in scheduler queue entry | Avoids core model/wire break while honouring form mode |
| **ADR-M8-07** | Physical-device E2E verified through real-TLS loopback harness | No Android hardware/SDK in environment; path fully implemented and host-tested |
| **ADR-M8-08** | Exact-pin rustls verifiers instead of CA chain validation | Accepts only pinned self-signed peers; TLS 1.3 handshake signatures remain verified |
| **ADR-M8-09** | `AuthenticateAck` signature carries certificate fingerprint bytes | Mutual TLS already authenticates; field retained for audit/correlation without wire change |
| **ADR-M8-10** | Unmeasured remote resource fields remain `Option` | Dashboard renders `Unknown`; never fabricates measurements |
| **ADR-M8-11** | Worker TLS config rebuilt per accepted connection | Newly paired peers take effect immediately without restarting listener |
| **ADR-M9-01** | TMP replay protection via monotonic sequence binding | Rejects replay/duplicate/gap; no retransmission window yet |
| **ADR-M9-02** | Bounded decompression and 64 MiB message size ceiling | Rejects zip bombs and oversized payloads without unbounded allocation |
| **ADR-M9-03** | Resource budget enforcement at worker boundary | Rejects oversized input/output and CPU overruns; desktop re-checks results |
| **ADR-M10-01** | Deterministic binary formats for tensor and image operations | Reproducible checksum-verified outputs with strict validation |
| **ADR-M11-01** | TetraKernel dynamic loading via libc `dlopen` matching actual C ABI | Optional acceleration with kill-switch, version/ABI checks and silent software fallback |
| **ADR-M12-01** | Procfs telemetry with honest non-Linux fallback | Real measured counters; unmeasured values stay zero/unknown rather than fabricated |
| **ADR-M12-02** | Recovery history derived from `RecoveryManager` audit entries | Bounded newest-first audit view in dashboard |
| **ADR-TETRA-01** | Build-time compilation of the Tetra-Lang phase kernel by the unmodified compiler | Genuine integration limited to compiler-supported self-contained subset; generated code wrapped with checked `TetraPhaseRuntime`; fold is opacity not encryption; TLS remains security boundary |
| **ADR-M13-01** | AI preprocessing binary formats (`image_to_tensor` CHW f64 scaling; `tokenize_text` whitespace/byte-pair deterministic output) | Deterministic checksum-verified outputs with explicit validation |
| **ADR-M14-01** | Augmentation/padding binary formats (`augment_image` fixed 32-byte header ops; `batch_pad` finite f64 sequences) | Reproducible deterministic preprocessing |
| **ADR-M14-02** | Adaptive placement uses measured outcomes only (EMA weight `samples/(samples+3)`, bounded 512 entries) | No fabricated estimates; static fallback when no samples |
| **ADR-M14-03** | Transport manager failover semantics (ordered selection, bounded attempts, missed-heartbeat threshold 3) | Matches Section 32.4 health/failover requirements |
| **ADR-M15-01** | Multi-worker candidate scoring and distribution strategies; default max 8 active workers | Implements Section 34.3–34.6 star topology and deterministic selection |
| **ADR-M16-01** | Host benchmark/fuzz harness without new external tools (`--quick` labelled smoke; deterministic xorshift corpus) | Works without package installation; results honest and reproducible |
| **ADR-TETRA-02** | Accepted Tetra-Lang compiler improvements P1–P6 (self-contained transition declarations, consistent phase codegen, per-generator sincos state, external runtime mode, phase clear/reset/has, standalone compile tests) | Removes broken external symbol emissions, fixes multi-compile UB, enables genuine TetraMesh lifecycle transitions and shared runtime |
| **ADR-TETRA-03** | TetraMesh lifecycle transitions execute generated Tetra-Lang `transition` declarations after Rust validation | Single validated state machine with genuine compiler-generated transition functions; debug source-phase assertion; fallback direct phase set only for future undeclared edges |
| **ADR-TETRAKERNEL-01** | TetraKernel discovery includes `TK_LIB_PATH` and `~/.local/lib/libtetrakernel.so`; dashboard reports kernel status/library path | Integrates with installed TetraKernel deployment and env.conf without modifying TetraKernel |
| **ADR-DESKTOP-01** | Local pure-Rust launcher fallback with loopback bind + per-launch token + embedded PhaseLink UI; Tauri remains primary when available | Provides a working desktop entry point without WebKit/npm; same backend commands; localhost token prevents unrelated local access |
| **ADR-OLLAMA-01** | Multi-endpoint complete-request Ollama routing with measured health/RTT, bounded per-endpoint queue, bounded timeout/failover, and measured tok/s accounting | Distributes complete inference requests without sharding or kernel changes; unmeasured values stay null; no TetraKernel/Ollama-service/Android modifications |
| **ADR-MONITOR-01** | Honest user-space remote telemetry over existing mutually-authenticated TMP `ResourceRequest`/`ResourceResponse`; optional fields, coordinator sanitisation/bounds, 2 s bounded polling, offline history preservation, local/remote/cluster separation | Remote Android cores are never presented as local Linux CPUs; no kernel/procfs/hotplug changes, no new Android permissions/root/Shizuku, no fabricated values; missing telemetry renders Unknown/Unavailable |
| **ADR-DIST-01** | Row-split combined `matrix_mul` execution uses existing scheduler/transport/executor; deterministic seeded benchmark with fresh input per run, measured medians/overheads, checksum + bit-identical verification; Android cpuidle sysfs and TrafficStats permission-free fallbacks when procfs is SELinux-restricted | Real physical execution verified with honest no-acceleration result; no synthetic performance values, no kernel/TetraKernel/Tetra-Lang changes; benchmark/combined APIs and dashboard visibility additive |

---

## 45. Document Validation

### 45.1 Completeness Checks

- Sections 01–46 are present in order and match the Table of Contents.
- Every TOC anchor corresponds to an existing heading.
- Revision history is append-only and preserves all prior entries.
- Modular `parts/` files concatenate exactly to `Tetra_Mesh__Architecture.md`.
- Appendix A (Native Tetra-Lang Integration) and ADR-013 are present and consistent with Sections 04.8–04.9 and the verified implementation.

### 45.2 Self-Consistency Checks

- Layer map (Section 03) agrees with the module responsibilities in Sections 04–41.
- Cross-references (e.g., Section 04.8, Section 32, Section 34, Section 42) resolve to existing sections.
- Milestone references in Sections 06, 09, 11 and 42 agree with the milestone table.
- Data model names match the wire types and Rust implementations.
- Phase IDs 0–9 are consistent between Section 04, `tetramesh-core`, desktop and Android.

### 45.3 Honesty Checks

- No physical 4D or quantum-computation claim is made for Tetra phases or superpose.
- Fold/unfold is documented as opaque phase-bound mixing, not encryption; TLS 1.3 is the confidentiality boundary.
- Distributed execution is not represented as physical resource pooling.
- Every performance number is labelled measured or target; unmeasured fields render `Unknown`.
- Physical-device, Android NDK/Gradle, frontend-build and `cargo-audit` gaps are explicitly recorded rather than claimed as passing.

### 45.4 Security and Privacy Checks

- Security controls matrix (Section 36.2) covers all listed threat actors.
- Transmitted vs local-only data lists (Section 37) match protocol messages.
- Resource limits, allowlist, mutual TLS and audit logging are documented for each execution path.
- Android permission matrix (Section 20.3) matches the manifest declarations.

### 45.5 Gap Checks

- Known environment blockers are listed in the project blocker log and referenced in Revision History.
- Sections reconstructed from in-document references are marked as such in the revision entry.
- Any unimplemented roadmap operation or future feature is explicitly marked as planned/future.

### 45.6 Validation Procedure

Run `python3 scripts/validate_architecture.py` from the repository root. The
script verifies:

1. Every `parts/*.md` file concatenates byte-for-byte to
   `Tetra_Mesh__Architecture.md`.
2. Section headings `## 01.` through `## 46.` exist exactly once and in order.
3. Every Table of Contents entry resolves to a matching heading anchor.
4. The Revision History contains the full ordered revision set and the
   pre-edit backup files are present with expected names.
5. Required subsections (including 4.8/4.9, 23.7, 25.6, 42–46) exist.
6. No corrupted heading markers (such as `3zemark8`) remain.

The procedure also runs the Rust verification gates:

```bash
cargo build --workspace
cargo test --workspace
cargo clippy --workspace --all-targets
cargo run -p tetramesh-fuzz -- 10000
cargo run --release -p tetramesh-bench -- --quick
```

and, when the desktop integration is installed:

```bash
~/.local/bin/tetramesh --print-kernel
desktop-file-validate ~/.local/share/applications/tetramesh.desktop
```

### 45.7 Validation Record (Revision 2.16)

- **Architecture structure:** Sections 01–46 present in order; all 46 TOC
  anchors resolve; `parts/` concatenation matches `Tetra_Mesh__Architecture.md`
  exactly; corrupted heading `3zemark8` repaired to `38`.
- **TetraMesh workspace:** `cargo build --workspace` clean;
  `cargo test --workspace` **219 passed, 0 failed** (core 5, transport 45,
  runtime 40, scheduler 46, android 40, desktop 33 + launcher 3 + E2E 4,
  fuzz 3, bench 0); TetraMesh workspace crates clippy-clean;
  `cargo build --workspace --release` clean.
- **Fuzz/property:** `cargo run -p tetramesh-fuzz -- 10000` completed 10,000
  deterministic corpus iterations without panic.
- **Benchmarks:** full Section 38.3 minimum-sample host suite measured and
  recorded in `docs/benchmarks.md`; smoke mode labelled separately.
- **Tetra-Lang compiler changes:** accepted P1–P6 applied; compiler/codegen
  tests (41 generator tests) pass, including standalone `rustc` compile tests
  for generated phase kernels and external shared runtime mode; generated
  TetraMesh lifecycle transitions (18 edges) and phase clear/reset/has tests
  pass. Pre-existing unrelated Tetra runtime/security/static-analysis test
  failures are recorded in `AGENT_BLOCKERS.md` and are not claimed as fixed.
- **Desktop integration:** `tetramesh-launcher` release build smoke-tested
  (health, state, job submission, pairing payload), loads installed
  TetraKernel 0.1.0 from `~/.local/lib/libtetrakernel.so`; desktop entry
  validates with `desktop-file-validate`; icon and launcher installed under
  `~/.local` and `~/Desktop/TetraMesh.desktop`.
- **Environment blockers unchanged:** physical Android device/ADB/NDK, Android
  Gradle build, desktop npm/Tauri bundle build, `cargo-audit`, target-hardware
  transport benchmarks.

### 45.8 Traceability Matrix

| Architecture requirement | Implementation | Verification |
|--------------------------|----------------|--------------|
| Phase lifecycle & Tetra-Lang phase subset (Section 04) | `tetramesh-core/src/phase.rs`, `tetra_lang.rs`, `resources/tetramesh_tetra_phase.tetra`, `build.rs` | Core tests (5), generator compile tests (41), E2E phase handle paths |
| Deterministic allowlist executor (Sections 08–09) | `tetramesh-runtime/src/executor.rs`, `resources/workload_registry.json` | Runtime tests (40), fuzz/property corpus |
| PhaseLink scheduling/adaptive placement (Sections 06, 34) | `tetramesh-scheduler/src/{scheduler,adaptive,cost_model,capability,worker,workload}.rs` | Scheduler tests (46) |
| TLS/TMP transport & pairing (Sections 10–14) | `tetramesh-transport/src/{tls,session,pairing,transport,tmp}` | Transport tests (45), E2E |
| Desktop backend & dashboard (Sections 24–32) | `tetramesh-desktop/src/{app,dashboard,telemetry,launcher,launcher_ui.html}` | Desktop tests (33) + E2E (4), launcher smoke test |
| Android worker backend (Sections 15–22) | `tetramesh-android/src/{app,network,shizuku,resources,jni_bridge}.rs` | Android tests (40), real-TLS E2E |
| TetraKernel optional integration (Section 23) | `tetramesh-runtime/src/tetrakernel.rs`, dashboard status, launcher status | Real-library load/ABI layout tests, `--print-kernel` |
| Release hardening (Sections 38–41) | `tetramesh-bench`, `tetramesh-fuzz`, `scripts/`, `.github/workflows/ci.yml`, docs | Full host benchmark suite, 10k fuzz corpus, desktop entry validation |
| Native Tetra-Lang integration appendix (Appendix A, ADR-013) | `resources/tetramesh_tetra_phase.tetra`, `crates/tetramesh-core/{build.rs,src/tetra_lang.rs}`, `scripts/verify_tetra_integration.sh` | `tetra_c` + `rustc` + assertion harness (`TETRA_VERIFY_OK`), core 5 tests, workspace 221 tests |

### 45.9 Validation Record (Revision 2.19)

- **Pre-edit backup:** `docs/architecture_backups/Tetra_Mesh__Architecture.backup_20261223_080513.md` (byte-identical copy, SHA-256 `5bbd88c4e9ed296857b5f829c1771793a14df17ba7a2affedec581c0e9521404`); all `parts/*.md` backed up under `docs/architecture_backups/parts_20261223_080513/`.
- **Additive changes:** Appendix A (`NATIVE TETRA-LANG INTEGRATION`, A.1–A.16), ADR-013 row, TOC entry, Revision 2.19 entry, Section 45.9 record, and revision metadata updates. All prior sections, ADRs, revision entries, Mermaid diagrams, tables, and code blocks remain present; validation compares the updated document against the pre-edit backup.
- **Tetra integration verification:** `./scripts/verify_tetra_integration.sh` compiled `resources/tetramesh_tetra_phase.tetra` through `tetra_c` (read-only sibling source, temporary `CARGO_TARGET_DIR`), compiled generated Rust with `rustc`, executed the assertion harness, and printed `TETRA_VERIFY_OK`.
- **Workspace verification:** `cargo test --workspace` **221 passed, 0 failed** (transport 47, runtime 40, scheduler 46, android 40, desktop 33 + launcher 3 + E2E 4, core 5, fuzz 3); `cargo clippy --workspace --all-targets` TetraMesh crates clean (sibling `tetra` emits pre-existing warnings); `python3 scripts/validate_architecture.py` passed.
- **Environment gates unchanged:** physical-device two-device E2E, clean Android Gradle rebuild, desktop npm/Tauri bundle, `cargo-audit`, and target-hardware transport benchmarks remain recorded blockers.

### 45.10 Validation Record (Revision 2.21)

- **Pre-edit backup:** `docs/architecture_backups/Tetra_Mesh__Architecture.backup_20261223_125855.md` and `docs/architecture_backups/parts_20261223_125855/` (byte-identical copies before edit; SHA-256 `46344887e1b4891a0c5da7ce090c9be2854345dc09ab017f7c69cc56d8f6a4ad`).
- **Additive changes:** Section 25.10, ADR-OLLAMA-01 row, Revision 2.21 entry, Section 45.10 record, and revision metadata updates only; all prior sections, ADRs, revision entries, tables, and Mermaid diagrams preserved.
- **Verification:** `cargo test --workspace` passed (271 tests: transport 51, runtime 41, scheduler 47, android 51, desktop 59 + launcher 3 + E2E 11, core 5, fuzz 3); TetraMesh crates clippy clean; `cargo run -p tetramesh-fuzz -- 10000` completed; `TK_DISABLE=1 cargo run --release -p tetramesh-desktop --example remote_bench` verified mutual-TLS loopback `matrix_mul_512` and `sha256_1mb` checksums; live launcher router smoke passed (`ROUTER_SMOKE_OK`); `python3 scripts/validate_architecture.py` passed.
- **Hardware gate:** physical SM-S901W (`R3CT30DW0YE`) was attached at session start with active ADB tunnels and installed TetraMesh 0.2.0, then physically disconnected before a fresh on-device benchmark/APK smoke; remaining environment gates unchanged.

### 45.11 Validation Record (Revision 2.22)

- **Pre-edit backup:** `docs/architecture_backups/Tetra_Mesh__Architecture.backup_20261223_132844.md` and `docs/architecture_backups/parts_20261223_132844/` (byte-identical copies before edit; SHA-256 `13264b09aa01a0e5c1324890b2e0eafcc9dad0ee2102c39f746b1e6d27a2c5be`).
- **Additive changes:** Section 29.6 (remote telemetry protocol, CPU utilisation calculation, sampling interval, Android limitations, UI integration, security, tests), Section 25.11 (desktop monitoring/tray), Section 14.3 telemetry note, ADR-MONITOR-01 row, Revision 2.22 entry, Section 45.11 record, and revision metadata updates only; all prior sections, ADRs, revision entries, tables, and Mermaid diagrams preserved.
- **Workspace verification:** `cargo test --workspace` — **271 passed, 0 failed** (transport 51, runtime 41, scheduler 47, android 51, desktop 59 + launcher 3 + E2E 11, core 5, fuzz 3); `cargo clippy --workspace --all-targets -- -D warnings` TetraMesh crates clean (sibling `tetra` emits pre-existing warnings); `cargo build --workspace --release` passed.
- **Remote telemetry tests added:** trusted worker connection telemetry and measured CPU/memory bounds; unknown/unpaired worker rejection; worker disconnection marking offline + cluster total update + graph removal; reconnection history preservation; multiple workers; sharing paused/resumed; worker disappearance during active jobs; Android `/proc/stat` delta/per-core parsing, memory/network/temperature parsing and bounds; coordinator missing/invalid telemetry sanitisation.
- **UI/Android verification:** embedded launcher DOM smoke (headless Chrome) rendered TETRAMESH REMOTE RESOURCES with LOCAL RESOURCES / REMOTE RESOURCES / CLUSTER SUMMARY; launcher `/api/state` exposed cluster summary; Kotlin compiled via Gradle; arm64 `libtetramesh.so` cross-built with NDK 26.1 and `app-debug.apk` rebuilt (new build copied to `TetraMesh-debug.apk`).
- **Hardware gate:** no physical Android device was attached to ADB during this revision (`adb devices` empty), so live SM-S901W telemetry/per-core/temperature verification and APK sideload remain pending reconnection. No Linux kernel, `/proc/cpuinfo`, CPU hotplug, TetraKernel internals, or Tetra-Lang compiler internals were modified.

### 45.12 Validation Record (Revision 2.23)

- **Pre-edit backup:** `docs/architecture_backups/Tetra_Mesh__Architecture.backup_20261223_165521.md` and `docs/architecture_backups/parts_20261223_165521/` (byte-identical copies before edit; SHA-256 `f72c7236b167394a9a6e9dbd3d1f54c526718533cb0f101ad904868d2dfd37d6`).
- **Additive changes:** Sections 25.12, 29.7, 38.8, ADR-DIST-01 row, Revision 2.23 entry, Section 45.12 record, and revision metadata updates only; all prior sections, ADRs, revision entries, tables, and Mermaid diagrams preserved.
- **Workspace verification:** `cargo test --workspace -j 4 --no-fail-fast` — **285 passed, 0 failed** (transport 51, runtime 41, scheduler 47, android 56, desktop 62 + launcher 3 + E2E 17, core 5, fuzz 3); `cargo clippy --workspace --all-targets -j 4 -- -D warnings` — TetraMesh crates clean (sibling `tetra` emits pre-existing warnings); `cargo build --workspace --release -j 4` — passed; `node --check` embedded UI script passed.
- **New automated coverage:** combined matrix_mul bit-identical verification, local/remote/combined benchmark correctness, thermal-constrained capacity removal + explicit failure + recovery, disconnect-before-dispatch failure, mock worker drop after JobAccept, telemetry timeout/stops-responding offline handling, cpuidle/TrafficStats/online-CPU fallback parsers, network snapshot fields, and dashboard benchmark state. Mock-server tests are explicitly simulation-based; real-TLS E2E tests use the Android worker backend.
- **Physical SM-S901W validation (executed on connected `R3CT30DW0YE`, Android 16, arm64-v8a, final APK):** target model/serial confirmed before install; rebuilt APK (SHA-256 `cb7cfba242f3e1811bbcc18b05aff12b5b4e8c9d6750c168022e8485535e58fe`) installed and matched installed package hash; worker service/pid/listener 15555 verified; telemetry matched Android memory total (7,571,677,184 B), battery level 95%, thermal zone temperature 31.128 °C, online CPU count 8, and reported bounded CPU/per-core (20.17% aggregate, 8 cores) + network RX/TX rates; distributed 512×512 benchmark (3-run median) measured local 44.97 ms, remote 342.00 ms (worker exec 44.00 ms, dispatch/transfer 298.00 ms), combined 241.51 ms (local half 28.88 ms, remote half 240.13 ms, worker exec 37.00 ms, verification 2.48 ms, orchestration 1.38 ms), speedups 0.131×/0.186×, all checksums verified and combined output bit-identical; physical force-stop/reconnect observed offline within ~0.26 s (graphs cleared, cluster totals updated, completed_jobs preserved at 6) and automatic recovery within ~2.80 s. Results: `/tmp/opencode/physical_validation_512.json`, `/tmp/opencode/physical_disconnect_recovery.json`, script `scripts/validate_physical_device.py`.
- **Android build validation:** `cargo build -p tetramesh-android --target aarch64-linux-android --release --features jni-bridge` passed; `./gradlew assembleDebug --no-daemon` passed. React/Tauri bundle not built because `desktop/node_modules` is absent (limitation reported, not claimed verified).
- **Limitations recorded:** Android 16 denies `/proc/stat` and `/proc/net/dev` to apps, so cpuidle-residency CPU (approximate; differs from shell `/proc/stat` sample timing) and TrafficStats network totals are used honestly; no acceleration claimed for tested workload/transport; no Linux kernel, `/proc/cpuinfo`, CPU hotplug, TetraKernel internals, or Tetra-Lang compiler internals modified.

---

## 46. Open Questions and Risk Register

### 46.1 Open Questions

| ID | Question | Current Position |
|----|----------|------------------|
| **Q1** | What is the minimum physical-device matrix for release E2E validation? | Linux desktop + one Android device over USB and one over Wi-Fi; documented as manual pre-release gate |
| **Q2** | Where should device private keys be persisted on desktop and Android? | Platform-specific secure storage is future work; current implementation keeps identity in memory and documents the gap |
| **Q3** | How should certificate auto-renewal interact with pinned peers? | 365-day validity; renewal requires re-pairing until an approved rotation protocol exists |
| **Q4** | What is the default mDNS discovery window? | 3 seconds (`DEFAULT_DISCOVERY_TIMEOUT`), configurable by caller; manual IP fallback documented |
| **Q5** | What is the MVP maximum worker count per coordinator? | 8 workers in star topology (Section 34.3), configurable |
| **Q6** | When should Shizuku degrade to STANDARD/DEGRADED? | After `MAX_RECONNECT_ATTEMPTS`; unavailable Shizuku never fails core functionality |
| **Q7** | Which desktop bundle formats are required for M16? | `.msi`/`.exe` on Windows and `.AppImage`/`.deb` on Linux via Tauri configuration |
| **Q8** | What dependency-audit policy applies when `cargo-audit` is unavailable? | Manual lockfile review recorded; `cargo-audit` gate deferred until tool installation is approved |
| **Q9** | How should desktop UI run when Tauri/WebKit/npm are unavailable? | Pure-Rust local launcher serves embedded PhaseLink UI on loopback with per-launch token; Tauri remains primary when toolchain is available |
| **Q10** | How should TetraKernel's installed layout be discovered? | Check `TETRAMESH_TETRAKERNEL_PATH`, `TK_LIB_PATH`, `~/.tetramesh`, `~/.local/lib`, `~/.local/share/tetramesh`, `/data/local/tmp`, and cwd; dashboard reports loaded path/features/kill-switch |

### 46.2 Risk Register

| ID | Risk | Likelihood | Impact | Mitigation / Status |
|----|------|------------|--------|---------------------|
| **R1** | Android SDK/NDK/Gradle unavailable in development environment | High | High | Host Rust builds/tests pass; Kotlin mirrors JNI; on-device build deferred and tracked |
| **R2** | Physical Android device/ADB absent; USB E2E not executed on hardware | High | High | Real-rustls loopback harness verifies protocol path; manual hardware run required pre-release |
| **R3** | `cargo-audit` unavailable and package installation not approved | Medium | Medium | Workspace build/test/clippy gates run; manual dependency review; audit gate deferred |
| **R4** | Desktop `node_modules` absent; frontend TypeScript/Vite build not run | Medium | Medium | Types/wrappers reviewed manually; build deferred until dependencies are available |
| **R5** | Device private keys not yet persisted in platform secure storage | Medium | High | Identity generated per session; secure keystore integration is planned future work; no credentials exposed |
| **R6** | Multi-transport failover complexity and state divergence | Medium | Medium | Shared TLS/TMP session path; transport manager health/failover state tracked and tested as it is wired |
| **R7** | mDNS multicast discovery unreliable in sandboxes/some networks | Medium | Medium | Manual IP:port resolution preferred before mDNS; multicast integration test skips honestly when unavailable |
| **R8** | TMP sequence-gap rejection without retransmission window may drop connections on lossy links | Medium | Medium | Connections close on gap; explicit retransmission/ack design deferred (ADR-M9-01) |
| **R9** | Compromised Android app or peer abusing Shizuku/privileged capabilities | Low | High | Narrow capability boundary, local-only audit, kill-switch, mutual TLS pinning, no arbitrary shell |
| **R10** | Crafted job input causing memory/CPU exhaustion or panic | Medium | High | Bounded codec/decompression, input/output/CPU budgets, arbitrary-byte decode tests, non-finite rejection |
| **R11** | Performance targets unverified on target hardware | Medium | Medium | Speedup computed from measured timestamps; benchmark harness and hardware runs tracked for M16 |
| **R12** | Misrepresentation of phase/fold/superpose or distributed execution claims | Low | High | Honest-distinction sections (4.1, 4.8, 45.3) and explicit non-goals; documentation validation gate |
| **R13** | Local launcher HTTP server exposed to other local processes/users | Low | Medium | Binds 127.0.0.1 only; random per-launch token required on every request and compared in constant time; request size/time bounds; no external assets/CORS |
| **R14** | Accepted Tetra-Lang compiler modifications drift from upstream/sibling changes | Medium | Medium | Minimal targeted codegen/runtime changes with backups, unit tests, standalone `rustc` compile tests, and documented decisions; re-verify when Tetra changes |
| **R15** | Pre-existing Tetra runtime/security/static-analysis test failures misread as regressions | Medium | Low | Clearly separated in blocker/progress records; compiler/codegen test suite and generated-code compile tests verified independently |

---

## Appendix A — NATIVE TETRA-LANG INTEGRATION

_Status: verified against the current Tetra-Lang compiler and the TetraMesh workspace (Revision 2.19)._

### A.1 Integration Overview

TetraMesh uses a **hybrid architecture**: Rust remains responsible for TLS 1.3
mutual authentication, transport, scheduling, workload execution, resource
budgets, Android JNI, desktop/UI integration, and security boundaries, while
genuine Tetra-Lang source is compiled at build time to provide the
phase-orchestration kernel used by the desktop coordinator and Android worker.

The integration is deliberately narrow and evidence-based:

- `resources/tetramesh_tetra_phase.tetra` is the hand-authored Tetra source.
- `crates/tetramesh-core/build.rs` runs the Tetra-Lang compiler
  (`Parser::parse_program` → `TypeChecker::check_program` →
  `CodeGenerator::generate`) from the sibling `tetra` crate and writes
  generated Rust to `OUT_DIR/tetramesh_tetra_phase.rs`.
- `crates/tetramesh-core/src/tetra_lang.rs` includes that generated file inside
  a module and exposes checked Rust wrappers through `TetraPhaseRuntime`.
- Desktop and Android job/lifecycle paths call those wrappers; the Rust phase
  engine and all existing runtime/security/transport code remain in place.

```
resources/tetramesh_tetra_phase.tetra
        │  (Parser → TypeChecker → CodeGenerator)
        ▼
OUT_DIR/tetramesh_tetra_phase.rs   (generated, never hand-edited)
        │  include! inside tetra_lang::generated
        ▼
TetraPhaseRuntime (checked Rust API)
        │
        ├── DesktopApp phase transitions / remote job handles
        └── Android worker JobSubmit phase-bound verification
```

### A.2 Verified Compiler Capabilities

The audit compiled real `.tetra` sources through the current `tetra_c` CLI,
compiled the generated Rust with `rustc`, and executed an assertion harness
(`scripts/verify_tetra_integration.sh`, `TETRA_VERIFY_OK`). Capability status:

| Capability | Status | Verified behaviour and limits |
|------------|--------|-------------------------------|
| `@Phase(n)` single-phase annotation | PARTIAL | Verified on `transition` declarations (18 declarations in the TetraMesh source) and with `current_phase()` returning `u32`. `struct@Phase(0)` parses/codegens but emits `use tetra_rt::phase::*` / `#[tetra_phase(...)]` and does not compile standalone without an external runtime. |
| `Phase(n..m)` range | PARTIAL | Accepted in labeled `superpose` (e.g. `Phase(0..2): expr`), but codegen transitions only to the range start and does not enforce the range end. Rejected by the current parser in function/transition signatures. |
| `transition` | VERIFIED | Generates a self-contained Rust function with a debug source-phase assertion and target-phase persistence; all 18 TetraMesh lifecycle edges compile and execute; wrong-phase calls fail the debug assertion. |
| `fold()` / `unfold()` (generic value form) | VERIFIED | Lowers to the phase-bound `MvFolded<T>` carrier; `tetra_c` output compiles standalone; harness verifies fold/unfold round-trip and phase-bound carrier behaviour. This form binds a value to a phase but does not provide scalar opacity. |
| `fold_scalar()` / `unfold_scalar()` / `folded_observe()` | VERIFIED | Generated scalar functions round-trip 64-bit payload bits through the phase/key mixing function; `folded_observe` returns a de-correlated projection, not the payload. Opacity, not encryption. |
| `superpose` (labeled) | VERIFIED | `superpose { Phase(5): a, Phase(6): b, Phase(7): c }` evaluates branches sequentially while switching phase contexts, restores the prior phase, and collapses with `+` (verified `10+20+30 = 60` and phase-id sum `18`). |
| `superpose` (unlabeled) | VERIFIED (compile-only) | Compiles and collapses expressions with `+`; not used by the TetraMesh kernel. |
| `assert_phase` | UNSUPPORTED (source syntax) | The parser has no `assert_phase` production; `tetra_c` reports `Undefined variable: assert_phase`. An AST/codegen path and the internal `mv_phase_assert` runtime helper exist (the latter is used by `continue@Phase` lowering), but TetraMesh does not depend on unsupported surface syntax. |
| `current_phase()` | VERIFIED | Generates `(mv_phase_get() as u32)`; compiles when the function return type is `u32`; harness verifies phase transitions. |
| `phase_transition`, `phase_get`, `phase_write`, `phase_read`, `phase_has`, `phase_clear`, `phase_reset` | VERIFIED | Used in the TetraMesh kernel; phase-local slots are isolated by phase; has/clear/reset semantics verified in the harness and core tests. |
| `jump@Phase(n)`, `continue@Phase(n)`, `break@Phase(n)` | VERIFIED (compile-level) | `jump@Phase(2)` compiles through `tetra_c` + `rustc`; parser/codegen unit tests cover continue/break phase forms; not used by TetraMesh runtime code. |
| `RuntimeMode::{Embedded,External}` + `phase_runtime_source()` | VERIFIED (compiler tests) | Tetra compiler tests cover embedded and external shared-runtime compilation; TetraMesh currently uses the default embedded mode. |

The capability audit did **not** modify the Tetra-Lang compiler or its source
tree. The compiler source already contained the reviewer-accepted P1–P6 changes
recorded in Section 4.9 and Revision 2.16; this revision used that source
read-only (building `tetra_c` in a temporary `CARGO_TARGET_DIR`).

### A.3 Actual Tetra Source Files

- **`resources/tetramesh_tetra_phase.tetra`** (149 lines) — the authoritative
  Tetra-Lang kernel. It declares:
  - phase helpers `tm_phase_enter`, `tm_phase_current`, `tm_phase_write`,
    `tm_phase_read`, `tm_phase_has`, `tm_phase_clear`, `tm_phase_reset`;
  - scalar fold helpers `tm_fold_scalar`, `tm_unfold_scalar`,
    `tm_folded_observe`;
  - all 18 validated lifecycle transitions
    (`tm_idle_to_discovery`, `tm_discovery_to_authentication`,
    `tm_authentication_to_capability`, `tm_capability_to_preparation`,
    `tm_preparation_to_distribution`, `tm_distribution_to_execution`,
    `tm_execution_to_verification`, `tm_verification_to_completion`,
    `tm_completion_to_idle`, the four cancel-to-idle edges, the three
    to-recovery edges, `tm_recovery_to_distribution`, and
    `tm_recovery_to_idle`);
  - labeled superposition helpers `tm_superpose_phase_sum` and
    `tm_superpose_phase_ids` over phases 5, 6, and 7.
- **`crates/tetramesh-core/build.rs`** — build-time compiler driver; writes the
  generated file and appends public Rust wrappers.
- **`crates/tetramesh-core/src/tetra_lang.rs`** — `PhaseBoundHandle`,
  `FoldError`, `TetraPhaseRuntime`, `job_phase_key`, and core integration
  tests.
- **`crates/tetramesh-desktop/src/app.rs`** — desktop lifecycle transitions and
  remote-job phase-bound handles.
- **`crates/tetramesh-android/src/network.rs`** — Android worker `JobSubmit`
  phase-bound verification and phase-local slot cleanup.
- **`scripts/verify_tetra_integration.sh`** — reproducible CLI compiler + rustc
  + execution harness verification.

### A.4 Compiler Invocation

The production build uses the compiler as a Cargo build dependency:

```toml
# crates/tetramesh-core/Cargo.toml
[build-dependencies]
tetra = { path = "../../.." }
```

`build.rs` performs the full compiler pipeline and emits the generated Rust into
`OUT_DIR`; `cargo:rerun-if-changed` is registered for the `.tetra` source. The
build fails closed if the Tetra source fails to parse or typecheck.

The standalone audit and regression script is:

```bash
# Builds tetra_c in a temporary target directory so the sibling Tetra repo
# remains read-only at the source level, then compiles and executes the
# generated Rust assertion harness.
./scripts/verify_tetra_integration.sh
```

Expected successful tail:

```text
Compiled .../resources/tetramesh_tetra_phase.tetra -> .../tetramesh_tetra_phase.rs
TETRA_VERIFY_OK
```

### A.5 Generated Rust Integration

The generated Rust is self-contained and thread-local: it defines
`MV_CURRENT_PHASE`, `MV_PHASE_STORE`, `mv_phase_*` helpers, `MvFolded<T>`,
`MvPhaseGuard`, `mv_fold_scalar` / `mv_unfold_scalar` / `mv_folded_observe`,
and the generated transition/superpose functions. `build.rs` strips crate-level
inner attributes (`#![...]`) so the file can be included inside a module, then
appends public wrappers such as `tetra_phase_enter`,
`tetra_lifecycle_transition`, `tetra_fold_scalar`, `tetra_unfold_scalar`, and
`tetra_superpose_phase_sum`.

`tetra_lang.rs` includes the generated file as:

```rust
mod generated {
    include!(concat!(env!("OUT_DIR"), "/tetramesh_tetra_phase.rs"));
}
```

Generated code is never edited by hand; it is regenerated by Cargo whenever the
`.tetra` source changes. The module carries scoped `allow` attributes for
generated-code warnings; handwritten TetraMesh crates remain clippy-clean.

### A.6 Phase Orchestration Integration

- The authoritative Rust phase model is `tetramesh_core::Phase` (IDs 0–9).
  `DesktopApp::advance_phase` validates an edge with
  `Phase::valid_transitions()` before changing session state.
- After validation, desktop calls
  `TetraPhaseRuntime::apply_lifecycle_transition(from, to)`. That wrapper syncs
  the generated source phase with `tetra_phase_enter(from)` and invokes the
  generated `tetra_lifecycle_transition(from, to)` dispatcher, which executes
  the matching Tetra-Lang `transition` declaration (including its debug
  source-phase assertion). If an edge is not declared, it falls back to
  `enter_phase(to)`; the Rust lifecycle validation remains authoritative.
- The desktop Phase Explorer records the transition trail and live
  `fold_handles_active` count.
- The Android worker uses generated phase-bound verification on incoming
  `JobSubmit` messages and clears its phase-5 local slot after verification.

### A.7 Fold/Unfold Integration

`TetraPhaseRuntime::fold_u64_bits(value, bound_phase, key)` transitions to the
bound phase, calls the generated `fold_scalar` (carrying the 64-bit payload
bit-exactly through an `f64`), obtains the `folded_observe` diagnostic
projection, restores the prior phase, and returns a `PhaseBoundHandle`.

`unfold_u64_bits(&handle, key)` checks the current generated phase against the
handle's bound phase before calling `unfold_scalar`; a mismatch returns
`FoldError::PhaseMismatch` without unfolding. The deterministic handle key
`job_phase_key(session_id, job_id)` XORs the first eight bytes of the session
and job IDs; it is an opacity/correlation handle key, not a transport secret.

Security boundary: this fold/unfold is **opaque phase-bound mixing, not
encryption, authentication, or key exchange**. TLS 1.3 mutual authentication and
certificate pinning remain the confidentiality/integrity boundary (Section 10.6
and Section 36). Phase-local memory is thread-local application state, not
hardware isolation.

### A.8 Superpose Integration

`tm_superpose_phase_sum` and `tm_superpose_phase_ids` in the Tetra source use
labeled `superpose { Phase(5): ..., Phase(6): ..., Phase(7): ... }`. The
generated code saves the prior phase, transitions into each labeled phase in
order, evaluates the branch, restores the prior phase, and collapses branch
values with `+`.

Tests assert `superpose_phase_sum(10, 20, 30) == 60`, the observed phase-id sum
`5 + 6 + 7 == 18`, and that the prior phase is restored. This is deterministic
sequential phase-context evaluation, **not quantum computation and not
automatic parallel/multi-core execution**. TetraMesh uses it as a compiler
semantics self-check and benchmark; job placement/concurrency remains in the
Rust scheduler and Tokio runtime.

### A.9 Runtime Interfaces

| Interface | Kind | Purpose |
|-----------|------|---------|
| `TetraPhaseRuntime::enter_phase(Phase) -> Option<Phase>` | wrapper | Set generated thread-local phase; return previous known phase |
| `TetraPhaseRuntime::current_phase() -> Option<Phase>` | wrapper | Read generated phase mapped to `Phase` |
| `TetraPhaseRuntime::apply_lifecycle_transition(Phase, Phase) -> bool` | wrapper | Execute generated transition declaration for a validated edge |
| `TetraPhaseRuntime::fold_u64_bits(u64, Phase, u64) -> PhaseBoundHandle` | wrapper | Create phase-bound opaque handle |
| `TetraPhaseRuntime::unfold_u64_bits(&PhaseBoundHandle, u64) -> Result<u64, FoldError>` | wrapper | Checked phase-bound unfold |
| `TetraPhaseRuntime::phase_local_write/read/has/clear/reset` | wrappers | Phase-local slot lifecycle |
| `TetraPhaseRuntime::superpose_phase_sum(u64, u64, u64) -> u64` | wrapper | Labeled superpose collapse |
| `TetraPhaseRuntime::superpose_phase_id_sum() -> u64` | wrapper | Generated superpose semantics self-check |
| `PhaseBoundHandle { bound_phase, bits, observation }` | type | Opaque handle plus diagnostic projection |
| `FoldError::{PhaseMismatch, InvalidPhase}` | error | Explicit phase-mismatch/invalid-phase diagnostics |
| `job_phase_key(&SessionId, &JobId) -> u64` | helper | Deterministic local handle key |

All generated state is thread-local; synchronous operations restore the prior
phase before returning. TetraMesh does not rely on thread-local phase state for
cross-thread session correctness.

### A.10 Compatibility Requirements

- **Compiler source:** sibling `tetra` crate at `../../..` relative to
  `crates/tetramesh-core`, exposed via `Parser`, `TypeChecker`, and
  `CodeGenerator` Rust APIs. The current source includes accepted P1–P6 changes
  (Revision 2.16); this revision made no Tetra-Lang or TetraKernel source
  changes.
- **Rust toolchain:** workspace edition 2021; build script uses `OUT_DIR` and
  fails closed on parse/typecheck errors.
- **Phase mapping:** TetraMesh uses phase IDs 0–9 matching `Phase`; generated
  `phase_get()` returns `u64`, while `current_phase()` codegen casts to `u32`.
- **Generated runtime:** embedded/self-contained thread-local mode is used by
  default; no external `tetra_rt` crate is required for the TetraMesh kernel.
  `RuntimeMode::External` and `phase_runtime_source()` exist in the compiler but
  are not yet used by TetraMesh.
- **Platforms:** the same `build.rs` runs for host desktop and Android
  cross-compilation; generated code has no platform-specific dependencies.
- **Reproducibility:** `./scripts/verify_tetra_integration.sh` builds `tetra_c`
  in a temporary target directory and verifies compilation and execution.

### A.11 Security Considerations

- Fold/unfold is **not encryption** and must never replace TLS 1.3 or be used
  for secret storage; the generated mixing is deterministic and keyed only for
  opacity/phase binding.
- Phase-local memory and generated phase state are thread-local software
  constructs, not a security sandbox or hardware isolation boundary.
- No arbitrary code execution is introduced: the only compiled Tetra source is
  the repository-controlled `.tetra` file; job execution remains restricted to
  the compiled-in workload allowlist with input/output/CPU budgets.
- The build-time compiler dependency is path-pinned in the workspace; compiler
  source changes require explicit review, backups, and tests (Risk R14).
- Generated code is kept separate from handwritten source and is never patched
  manually; `tetra_lang::generated` warning allowances are scoped to generated
  code only.
- Existing security checks (mutual TLS, certificate pinning, TMP sequence
  validation, bounded decoding, resource guards) remain unchanged and tested.

### A.12 Performance Measurements

Measured with `crates/tetramesh-bench` on Linux x86_64, 8 logical CPUs, release
build (2026-12-22), recorded in `docs/benchmarks.md`:

| Benchmark | Iterations | min_ms | mean_ms | max_ms |
|-----------|-----------:|-------:|--------:|-------:|
| `bm_matrix_mul_1024` | 50 | 580.8970 | 764.5341 | 2044.3441 |
| `bm_sha256_1mb` | 100 | 4.1188 | 4.4126 | 5.7101 |
| `bm_zlib_compress_10mb` | 30 | 19.3254 | 21.0209 | 23.9666 |
| `bm_tmp_roundtrip` | 1000 | 0.0011 | 0.0012 | 0.0241 |
| `bm_tetra_phase_fold_unfold` | 10000 | 0.0000 | 0.0000 | 0.0167 |

A separate 1-iteration `--quick` smoke run is recorded in the same file and is
labelled as smoke data, not the Section 38.3 minimum-sample suite. These are
host measurements, not target-hardware release measurements; no claim of
TetraKernel acceleration or Tetra-vs-Rust speedup is made without a dedicated
comparative benchmark. USB/Wi-Fi transport and physical-device benchmarks remain
hardware-gated.

### A.13 Rust Fallback Implementation

Rust remains the reliable foundation:

- `crates/tetramesh-core/src/phase.rs` defines the authoritative phase enum,
  transition validation, and state machine.
- `TetraPhaseRuntime::apply_lifecycle_transition` falls back to
  `enter_phase(to)` if a future validated edge is not yet declared in Tetra.
- Workload execution, scheduling, recovery, resource budgets, TLS/TMP
  transport, Android JNI, dashboard telemetry, and the local launcher are
  implemented in Rust and are not replaced by Tetra.
- Optional TetraKernel acceleration has an unconditional pure-Rust software
  fallback (Section 23.5); Tetra integration does not make the application less
  reliable, and all existing tests continue to pass.

### A.14 Integration Tests

- `cargo test -p tetramesh-core` — 5 tests pass, including generated phase
  transition/memory isolation, phase-bound fold/unfold and wrong-phase
  rejection, all 18 lifecycle transitions, phase-local has/clear/reset, and
  labeled superpose switching/restoration.
- `cargo test --workspace` — **221 passed, 0 failed** (core 5, transport 47,
  runtime 40, scheduler 46, android 40, desktop 33 + launcher 3 + E2E 4, fuzz 3,
  bench 0).
- `./scripts/verify_tetra_integration.sh` — compiles
  `resources/tetramesh_tetra_phase.tetra` through `tetra_c`, compiles the
  generated Rust with `rustc`, executes the assertion harness, and prints
  `TETRA_VERIFY_OK`.
- Real-TLS desktop ↔ Android worker E2E tests exercise the coordinator and
  worker phase-bound job path; the Android crate unit tests cover worker job
  budget/phase behaviour.
- `cargo run -p tetramesh-fuzz -- 10000` — 10,000 deterministic corpus
  iterations completed without panic (recorded in `docs/benchmarks.md`).
- `python3 scripts/validate_architecture.py` — verifies parts concatenation,
  sections, TOC anchors, appendix, ADR-013, revision history, and preserved
  document structure.

### A.15 Known Limitations

- The sibling Tetra-Lang compiler source already carries the accepted P1–P6
  changes recorded in Section 4.9/Revision 2.16; this revision did not modify
  Tetra-Lang or TetraKernel source. Compiler drift from upstream is tracked as
  Risk R14.
- `assert_phase` surface syntax is unsupported by the current parser; the
  internal `mv_phase_assert` helper is available only through lowered constructs
  such as `continue@Phase`.
- `Phase(n..m)` ranges are not enforced at runtime; codegen uses the range start
  in labeled superpose and rejects ranges in several signature positions.
- Phase-annotated structs/types do not compile standalone with the embedded
  runtime (they emit external `tetra_rt` references); TetraMesh does not use
  them.
- Generated phase state is thread-local; no cross-thread phase context
  propagation is implemented.
- Labeled superpose is sequential deterministic evaluation; it is not parallel
  execution or quantum computation.
- Fold/unfold is opacity/phase binding, not encryption.
- Generated-code warning allowances are scoped to the generated module; the
  sibling Tetra crate emits its own pre-existing build warnings.
- Physical-device two-device E2E, Android Gradle rebuild in a clean
  environment, desktop npm/Tauri bundle build, `cargo-audit`, and target-hardware
  transport benchmarks remain environment/approval gates (see
  `AGENT_BLOCKERS.md`).

### A.16 Remaining Research Questions

1. Should P7 diagnostics be implemented so unsupported phase constructs fail
   with clear compiler errors instead of generated-code errors?
2. Should TetraMesh adopt `RuntimeMode::External` with a single shared runtime
   module across generated Tetra sources, and what symbol-visibility boundaries
   would that require?
3. Should `assert_phase` gain a parser/typechecker surface syntax, and how
   should it interact with Rust-side lifecycle validation?
4. What runtime semantics should `Phase(n..m)` ranges have (allowed phases,
   transition bounds, diagnostics)?
5. Can phase-annotated structs/types be made self-contained and useful for
   phase-scoped job payloads without weakening the Rust security model?
6. How should thread-local generated phase state be propagated or isolated
   across Tokio worker threads and Android JNI calls?
7. What comparative benchmark would establish Tetra-generated transition/fold
   overhead versus a pure-Rust implementation on desktop and target Android
   hardware?
8. What is the policy for syncing accepted P1–P6 compiler changes with upstream
   Tetra-Lang and preventing silent drift?

---

## Revision History

### Revision 2.23 — Physical Android Validation, Combined Benchmark Execution and Recovery Verification

- [x] Validated physical Samsung SM-S901W (`R3CT30DW0YE`, Android 16, arm64-v8a): confirmed target identity before install, installed rebuilt APK (hash matched), verified worker service/native library operation and mutual-TLS USB connection, and confirmed real remote `matrix_mul` computation with verified results.
- [x] Added deterministic local/remote/combined `matrix_mul` execution (`combined.rs`, `submit_combined_job`) using existing scheduler/transport/executor; combined splits rows concurrently local/remote, verifies half checksums/phase handles, assembles output and compares bit-for-bit with local reference.
- [x] Added reproducible `run_benchmark` (fresh deterministic seed per run, medians, separated worker exec/dispatch-transfer/verification/orchestration overhead, honest speedups) plus `BenchmarkReport` dashboard state, launcher `/api/benchmark` + `/api/submit_combined`, Simple Mode/React benchmark panel, and `scripts/validate_physical_device.py`.
- [x] Added permission-free Android 16 fallbacks: cpuidle sysfs idle-delta per-core/aggregate CPU sampling when `/proc/stat` is SELinux-denied, TrafficStats cumulative network RX/TX fallback when `/proc/net/dev` is denied, and online CPU count from `/sys/devices/system/cpu/online`; live telemetry verified against Android memory/battery/thermal/online-CPU diagnostics.
- [x] Propagated live thermal/battery/memory telemetry into scheduler capability snapshots; added E2E/mock tests for thermal capacity removal/recovery, disconnect before dispatch, worker drop after JobAccept, telemetry timeout/stops-responding, and benchmark/combined verification. Physical force-stop/reconnect verified offline graph removal, cluster updates, history preservation, and automatic recovery.
- [x] Measured physical 512×512 benchmark (3-run median, final APK): local 44.97 ms, remote 342.00 ms (worker 44.00 ms), combined 241.51 ms (verification 2.48 ms); speedups 0.131×/0.186× with all checksums verified — no acceleration claimed. Verified 285 workspace tests pass, Clippy clean, release build, Android arm64/Gradle build; React/Tauri bundle unbuilt due missing node_modules.
- [x] Updated architecture Sections 25.12, 29.7, 38.8, ADR-DIST-01, Section 45.12, revision metadata; backup `docs/architecture_backups/Tetra_Mesh__Architecture.backup_20261223_165521.md`; validation passes.

### Revision 2.22 — Remote CPU/Resource Monitoring and Optional Tray Model

- [x] Extended TMP `ResourceMetrics` with optional backward-compatible telemetry (aggregate/per-core CPU, total/available/utilisation memory, network rates, battery/thermal, temperature, active/completed/failed jobs, execution time); coordinator sanitises and bounds all values and never fabricates missing data.
- [x] Added permission-free Android telemetry sampler (`crates/tetramesh-android/src/telemetry.rs`): `/proc/stat` aggregate/per-core delta utilisation, `/proc/meminfo`, `/proc/net/dev`, sysfs thermal zone + public battery-temperature broadcast fallback; no root/Shizuku/new permissions; honest `None`/empty on restricted devices.
- [x] Automatic connect telemetry request + bounded 2 s polling (1.5 s timeout, busy-channel and paused-sharing skip) in launcher and Tauri loop; disconnect/transport failure marks offline, removes active CPU graphs, preserves historical metrics/counters, updates cluster totals; reconnect restores online and preserves history; scheduler deregisters disappeared workers.
- [x] Desktop dashboard model/UI: **TETRAMESH REMOTE RESOURCES** panel with LOCAL RESOURCES / REMOTE RESOURCES / CLUSTER SUMMARY in embedded launcher Simple Mode and React mirror; per-device fields/graphs/offline state; Advanced Resource Monitor updated; optional pure-Rust tray model with sharing/workers/jobs/connection status and Open/Pause/Resume actions.
- [x] Expanded the real-TLS E2E suite to 11 tests (6 new: trusted telemetry, unknown worker rejection, disconnect, reconnect, sharing paused/resumed, disappearance during active job; multiple-worker test extended with per-device telemetry assertions), plus coordinator sanitisation/bounds tests, Android telemetry parser tests, and tray tests. Verified 271 workspace tests pass, Clippy clean, release build, headless UI smoke, Kotlin Gradle compile, arm64 native build/APK rebuild.
- [x] Updated architecture Sections 29.6, 25.11, 14.3 note, ADR-MONITOR-01, Section 45.11, and revision metadata; backup `docs/architecture_backups/Tetra_Mesh__Architecture.backup_20261223_132844.md`; physical SM-S901W telemetry remains pending reconnection.

### Revision 2.21 — Recovery Verification and Multi-Endpoint Ollama Request Routing

- [x] Recovered project state and verified host-side functionality: workspace tests (271 passed, 0 failed), TetraMesh crate clippy clean, 10,000-iteration fuzz corpus, and real mutual-TLS loopback remote benchmark (`matrix_mul_512`, `sha256_1mb`, checksums verified).
- [x] Verified physical-device status: SM-S901W (`R3CT30DW0YE`) was attached at session start with ADB forwards/reverse active and installed TetraMesh 0.2.0; the device physically disconnected mid-session, so fresh on-device baseline/APK reinstall remain pending reconnection.
- [x] Implemented `crates/tetramesh-desktop/src/ollama_router.rs`: env-configured endpoint registry, measured `/api/tags` health/RTT probing with TTL cache, latency/round-robin/ordered strategies, bounded per-endpoint concurrency queue, bounded timeout/failover, and measured per-endpoint tok/s accounting; wired launcher endpoints (`/api/ollama/endpoints`, `/api/ollama/probe`, routed `/api/ollama/generate`) and embedded dashboard panel.
- [x] Added 10 router tests with mock HTTP servers (including failover, timeout, queue serialization, no fabricated eval metadata) and verified via isolated module run (14 passed) and live launcher smoke (`ROUTER_SMOKE_OK`); no TetraKernel, Tetra-Lang, system Ollama, or Android runtime changes.
- [x] Updated architecture Section 25.10, ADR-OLLAMA-01, validation record 45.10, and revision metadata; backup `docs/architecture_backups/Tetra_Mesh__Architecture.backup_20261223_125855.md`; validation passes.

### Revision 2.20 — USB Auto-Connect, Rename, QR Reliability, Laptop Boost, Select-All and Benchmarks

- [x] Fixed QR scanning reliability: error-correction L, 4-module quiet zone, larger QR displays (desktop 420 px, PyQt 360 px, Android 300 dp), ZXing core decode verification; Android QR-only scan options.
- [x] Fixed automatic USB pairing/connect: desktop ADB reverse/forward auto-tick with timeout, raw-socket phone pairing poll with scoped loopback cleartext config, desktop fingerprint-change re-pinning; verified `workers_connected=1` with USB transport.
- [x] Added connected-device banner + rename on Android and desktop (`/api/rename_device`, persisted peer alias); verified rename on both sides.
- [x] Added mega boost UI: Select all applications, Clear, Select all process/workload profiles, Autopilot toggle, per-app Boost; phone-initiated **Boost Connected Laptop** via scoped `control_token` + `/api/peer_boost` fixed allowlisted warmup/benchmark.
- [x] Added before/after benchmark settings: Android TetraKernel arena benchmark and desktop 1 MiB transform benchmark with warmup metrics, exposed in Android UI, desktop dashboard and PyQt panel.
- [x] Updated architecture Sections 25.9 and revision metadata; backup `Tetra_Mesh__Architecture.md.backup-pre-m2.20`; validation passes.

### Revision 2.19 — Native Tetra-Lang Integration Appendix and Verification

- [x] Added **Appendix A — NATIVE TETRA-LANG INTEGRATION** to `parts/15_roadmap_risk.md` and regenerated `Tetra_Mesh__Architecture.md`, covering integration overview, verified compiler capabilities (VERIFIED/PARTIAL/UNSUPPORTED), actual Tetra source, compiler invocation, generated Rust integration, phase orchestration, fold/unfold, superpose, runtime interfaces, compatibility, security, measured performance, Rust fallback, integration tests, known limitations, and remaining research questions.
- [x] Added **ADR-013: Native Tetra-Lang Integration Strategy** to Section 44 (verified absent before insertion); preserved ADR-001–ADR-008 and all existing ADR-M/TETRA/TETRAKERNEL/DESKTOP/PYQT/ANDROID records.
- [x] Added `scripts/verify_tetra_integration.sh`: compiles `resources/tetramesh_tetra_phase.tetra` via `tetra_c` using a temporary `CARGO_TARGET_DIR` (Tetra source read-only), compiles generated Rust with `rustc`, executes an assertion harness covering phase transitions/memory, fold/unfold, phase-local lifecycle, all 18 lifecycle transitions, and labeled superpose; verified `TETRA_VERIFY_OK`.
- [x] Updated `scripts/validate_architecture.py` to validate Appendix A, ADR-013, Revision 2.19, and the new TOC anchor.
- [x] Verification this revision: `cargo test --workspace` **221 passed, 0 failed**; `cargo clippy --workspace --all-targets` TetraMesh crates clean (sibling Tetra emits pre-existing warnings); `scripts/verify_tetra_integration.sh` passed; `python3 scripts/validate_architecture.py` passed; backup preserved at `docs/architecture_backups/Tetra_Mesh__Architecture.backup_20261223_080513.md` (SHA-256 verified before edit).
- [x] No Tetra-Lang or TetraKernel source files were modified in this revision.

### Revision 2.18 — TetraMesh Android APK, QR/IP-Key/USB Pairing, Autopilot Boost

- [x] Android app branded **TetraMesh** (label, version 0.2.0) and integrated with TetraKernel (`libtetrakernel.so` + `io.tetrakernel.NativeBridge`) alongside `libtetramesh.so` (ARM64); fixed pre-existing Kotlin JNI overload collisions and downgraded kotlinx-serialization to 1.6.2 for Kotlin 1.9.25.
- [x] Added auto-listener (port 15555 fallback ephemeral), pairing payload/QR generation (ZXing), camera QR scanning (zxing-android-embedded; CAMERA explicitly approved), pairing key paste, USB prompt, and Wi-Fi/Bluetooth auto-setup (BLE advertise/scan; data transport remains separate milestone and is reported honestly).
- [x] Added `BoostManager` with automatic TetraKernel warmup, autopilot/boost toggles, advanced launchable-app selector and per-app Boost launch; no cross-process injection (honest allowlist boundary preserved).
- [x] Desktop launcher: added vendored `qrcode.js`/`jsQR.js` QR rendering and browser camera scanning, `/api/pair_connect`, `/api/usb_devices`, `/api/usb_connect`, IP+key manual pairing, and PyQt6 dashboard QR/pair/USB controls.
- [x] Built and verified `TetraMesh-debug.apk` (21 MiB, v2 signed, arm64-v8a, libtetramesh.so + libtetrakernel.so); sideloaded via ADB to connected Samsung device; worker service running, listener on 15555, all declared runtime permissions including Shizuku API_V23 granted via ADB.
- [x] Updated architecture Sections 20.6, 25.8 and backups (`Tetra_Mesh__Architecture.md.backup-pre-m2.18`); validation script passes with revisions 2.1–2.18.

### Revision 2.17 — PyQt6 TetraKernel Dashboard Integration

- [x] Patched the installed PyQt6 TetraKernel tray/dashboard (`~/.local/bin/tkd`) via `scripts/integrate_tkd_tetramesh.py` with a `TetraMeshClient`, a live TetraMesh × TetraKernel PhaseLink panel (status, operation/input/mode, submit job, open PhaseLink dashboard), tray action, mesh-overlay claw-T icon, and updated window/tray titles; backup preserved at `~/.local/bin/tkd.backup-pre-tetramesh`.
- [x] Restarted the TetraKernel daemon; verified new window `TetraKernel × TetraMesh Elite Dashboard` is live and the integrated client starts the loopback launcher, reads state, submits a `blake3` job, and verifies the checksum.
- [x] User-level install only (no sudo/privileged commands required); TetraKernel source repository unchanged.
- [x] Architecture updated additively with Section 25.7; backup `Tetra_Mesh__Architecture.md.backup-pre-m2.17`; validation script passes (46 sections, 46 TOC anchors, revisions 2.1–2.17).

### Revision 2.16 — Accepted Tetra-Lang Compiler Improvements, Desktop Integration, Architecture Completion

- [x] **Accepted Tetra-Lang proposals applied (P1–P6):** self-contained `transition` declarations (persist target phase, debug source assertion), consistent inline phase codegen (`phase_id_expr`, `fold`/`unfold` via `MvFolded<T>`, `jump`/`continue`/`assert_phase`/`current_phase`/`->@Phase`), per-generator `sincos_emitted` (removed `static mut` UB), `RuntimeMode::{Embedded,External}` + `phase_runtime_source()`, `phase_has`/`phase_clear`/`phase_reset` builtins, standalone `rustc` compile tests, and `for (item in collection)` parser fix. Backups of edited Tetra files retained under `/tmp/opencode/tetra_pre_apply_backup/`. Pre-existing unrelated Tetra runtime/security/static-analysis test failures documented, not claimed fixed.
- [x] **TetraMesh genuine integration extended:** `resources/tetramesh_tetra_phase.tetra` declares all 18 validated lifecycle transitions and phase-local clear/reset/has helpers; `DesktopApp::advance_phase` executes generated Tetra-Lang transition declarations after Rust validation; Android worker clears its phase-5 job context slot; core tests cover all lifecycle edges and phase-local memory lifecycle.
- [x] **TetraKernel integration:** library discovery includes `TK_LIB_PATH` and `~/.local/lib/libtetrakernel.so`; `TetraKernel::library_path()` exposed; dashboard `TetrakernelStatus` reports availability/version/path/features/kill-switch; ABI layout test against read-only `tetrakernel.h`.
- [x] **Desktop launcher & installation:** added pure-Rust `tetramesh-launcher` local dashboard server (127.0.0.1-only, per-launch token, embedded PhaseLink UI, full backend command coverage) and generated TetraMesh × TetraKernel icon; `scripts/install_desktop_integration.sh` installed launcher wrapper (`~/.local/bin/tetramesh`), icon (`~/.local/share/icons/tetramesh.png` + hicolor sizes), desktop entry (`~/Desktop/TetraMesh.desktop`), and application menu entry (`~/.local/share/applications/tetramesh.desktop`); `desktop-file-validate` passes; launcher loads installed TetraKernel 0.1.0 and executes a verified job.
- [x] **Architecture completion:** repaired corrupted heading `3zemark8` → `38`; added Sections 4.9, 23.7, 25.6, 42.5–42.7, 43.1–43.2, expanded ADR/validation/risk/open-question registers, and added `scripts/validate_architecture.py`; all 46 TOC anchors resolve and `parts/` concatenation matches the master document exactly. Pre-edit backups: `Tetra_Mesh__Architecture.md.backup-pre-m2.16` and `/tmp/opencode/parts_backup_pre_m2.16/`.
- [x] Verification: `cargo test --workspace` **219 passed, 0 failed** (core 5, transport 45, runtime 40, scheduler 46, android 40, desktop 33 + launcher 3 + E2E 4, fuzz 3, bench 0); TetraMesh crates clippy-clean; `cargo build --workspace --release` clean; fuzz 10,000 iterations; full host benchmark suite recorded in `docs/benchmarks.md`; launcher smoke test passed.
- [ ] Environment-blocked gates unchanged: physical Android device/ADB/NDK, Android Gradle build, desktop npm/Tauri bundle build, `cargo-audit`, target-hardware transport benchmarks.

### Revision 2.15 — TLS 1.3 Enforcement, TetraKernel ABI Layout Verification, Proposal Staging

- [x] Restricted rustls client/server configurations in `tetramesh-transport/src/tls.rs` to TLS 1.3 only (Sections 10.6, 36.7); existing mutual-TLS/TMP tests pass.
- [x] Verified `tetramesh-runtime/src/tetrakernel.rs` C ABI structs against the read-only TetraKernel public header (`tetra_kernel/android/app/src/main/jni/include/tetrakernel.h`): added layout/offset test for telemetry structs and ring header (sizes 40/40/40/128/248), header constants (`TK_MEMO_MAX_BYTES`, `TK_ERR_NOTFOUND`, ring flags), and used the named not-found constant.
- [x] Confirmed Tetra-Lang compiler source inspection (`/home/daniel/Desktop/Code/Tetra/src/compiler`) and staged reviewable Tetra-Lang modification proposals at `docs/proposals/tetra_lang_modifications.md` (mirror `/tmp/opencode/tetra_lang_modifications.md`); **no Tetra-Lang or TetraKernel files modified**.
- [x] Verification: workspace tests **214 passed, 0 failed**; TetraMesh workspace crates clippy-clean; `cargo build --workspace --release` clean.
- [ ] Environment-blocked gates unchanged: physical Android device/ADB, Android SDK/NDK/Gradle, desktop npm build, `cargo-audit`, target-hardware transport benchmarks.

### Revision 2.14 — Topology Map, Tetra-Lang Phase Sync, Full Host Benchmark Suite

- [x] Added `TopologyState` (coordinator node, worker nodes, transport edges, aggregate cluster stats) to the desktop dashboard model, populated from live connections, with TypeScript mirror types and a React `TopologyMap` SVG component (Section 34.7).
- [x] Extended genuine Tetra-Lang integration: desktop `advance_phase` synchronizes the generated phase state with the validated session lifecycle; Android worker `JobSubmit` verification exercises generated phase-local memory (`phase_write`/`phase_read`) in addition to phase-bound fold/unfold (Section 4.8).
- [x] Ran the full Section 38.3 minimum-sample benchmark suite on the development host (matrix 50 iterations, sha256 100, zlib 30, TMP 1000, Tetra phase 10000) and recorded the measured results in `docs/benchmarks.md`; smoke results retained separately. Target-hardware/transport benchmarks remain hardware-gated.
- [x] Verification: workspace tests **213 passed, 0 failed**; TetraMesh workspace crates clippy-clean; fuzz corpus 10,000 iterations passed without panic.
- [ ] Environment-blocked gates unchanged: physical Android device/ADB USB run, Android SDK/NDK/Gradle build, desktop `npm install`/bundle build, `cargo-audit`, target-hardware transport benchmarks.

### Revision 2.13 — M15 Multi-Device Expansion and M16 Release Hardening

Implementation work completed and verified:

- [x] **M15 Multi-Device Scheduling:** added `CandidateWorker`/`MultiWorkerSchedulingDecision`, weighted candidate scoring (`speedup*0.5 + capability*0.3 + trust*0.2`), and distribution strategies `BestWorker`, `RoundRobin`, `LeastLoaded`, `DataLocal`, and `Custom` callback in `tetramesh-scheduler`; scheduling decisions now expose candidate lists and reasons.
- [x] **M15 Topology Governance:** default max 8 active workers with `try_register_worker` enforcement (re-registration allowed, deregistered workers free slots); desktop connection path rejects workers beyond the limit before mutating state; `mark_job_dispatched` feeds active-job counts used by `LeastLoaded`.
- [x] **M15 Multi-Device Dashboard:** added per-worker `cpu_cores` to remote resource snapshots and aggregate cluster stats (`total_cluster_cores`, `total_cluster_memory_bytes`, `total_active_jobs`, `aggregate_throughput_bytes_s`) to `SessionStats`; TypeScript types and `MainDashboard`/`ResourceMonitor` updated to render them (Unknown when unmeasured).
- [x] **M15 E2E:** added real-TLS two-worker E2E test (`desktop_distributes_jobs_across_two_android_workers`) covering pairing, simultaneous connections, round-robin remote dispatch, per-worker completion, dashboard cluster stats, and transport failover history.
- [x] **M16 Benchmark Harness:** added `crates/tetramesh-bench` measured harness (`bm_matrix_mul_1024`, `bm_sha256_1mb`, `bm_zlib_compress_10mb`, `bm_tmp_roundtrip`, `bm_tetra_phase_fold_unfold`) with configurable iteration cap; ran release smoke (`--quick`, 1 iteration each) and recorded actual results in `docs/benchmarks.md`.
- [x] **M16 Fuzz/Property Harness:** added `crates/tetramesh-fuzz` deterministic corpus targets (TMP decode, capability response parse, job payload decode, frame length validation, registry JSON) with tests; ran 10,000 corpus iterations without panic.
- [x] **M16 Scripts/CI/Docs:** added `scripts/{run_benchmarks,run_e2e_tests,adb_forward_setup,pair_devices}.sh`, `.github/workflows/ci.yml`, `docs/benchmarks.md`, and updated README structure/roadmap.
- [x] Verification: workspace tests **213 passed, 0 failed** (transport 45, runtime 39, scheduler 46, android 40, desktop 33 + E2E 4, core 3, fuzz 3, bench 0); TetraMesh crates clippy-clean (`cargo clippy --workspace --all-targets`).
- [ ] **Environment-blocked M16 gates (recorded, not claimed):** physical Android device/ADB USB run; Android SDK/NDK + Gradle build; desktop `npm install`/frontend bundle build; `cargo-audit` (not installed, installation requires approval); full minimum-sample benchmark suite not yet run on target hardware (smoke results recorded).

### Revision 2.12 — M13 AI Preprocessing and M14 Adaptive Scheduling/Transport

Implementation work completed and verified:

- [x] **M13 AI Preprocessing Workloads:** added deterministic `image_to_tensor` (HWC bytes to CHW f64 tensor scaled to `[0,1]`) and `tokenize_text` (whitespace and deterministic byte-pair modes) to `tetramesh-runtime::executor`, with validation, resource profiles, registry entries (21→23 total after M14), and unit tests.
- [x] **M14 Augmentation/Batching Workloads:** added deterministic `augment_image` (horizontal/vertical flip, 180°/90° rotation, crop) and `batch_pad` (finite f64 sequence padding) with tests and registry entries.
- [x] **M14 Adaptive Scheduling:** added `tetramesh-scheduler/src/adaptive.rs` bounded measured-outcome model (EMA blending into local/remote execution estimates; failures update worker reliability without contaminating timing estimates); scheduler records local/remote outcomes, supports adaptive estimates/clear, and uses them for predictive placement; desktop coordinator records measured outcomes.
- [x] **M14 Adaptive Transport Manager:** implemented ordered selection, bounded failover with history, health checks and missed-heartbeat accounting in `tetramesh-transport/src/transport.rs` with mock-transport tests; desktop transport panel now reports preference-derived policy, standby when another transport kind is connected, and connection/failover history.
- [x] Fixed a pre-existing TetraKernel test race by serializing tests that touch the process-global kernel memo cache.
- [x] Verification: workspace tests **204 passed, 0 failed** (transport 45, runtime 39, scheduler 41, android 40, desktop 33 + E2E 3, core 3); TetraMesh workspace crates clippy-clean (`cargo clippy --workspace --all-targets`).
- [ ] **Remaining:** M15 multi-device expansion, M16 release hardening/packaging, and the environment-blocked physical-device/Android-NDK/frontend-build/`cargo-audit` gates.

### Revision 2.11 — Documentation Repair (Sections 42–46) and Remaining Milestones

- [x] Restored the five architecture sections referenced by the Table of Contents but previously absent from the file: Section 42 (Development Milestones), Section 43 (Future Research), Section 44 (Architecture Decision Records), Section 45 (Document Validation), and Section 46 (Open Questions and Risk Register). Content was reconstructed from the existing revision history, in-document cross-references, and the implementation decision log without altering any pre-existing section or revision entry. Pre-edit backups were verified by SHA-256 (`Tetra_Mesh__Architecture.md.backup-pre-sections-42-46`, `parts/15_roadmap_risk.md.backup-pre-sections-42-46`) and the edit was insertion-only.

### Revision 2.10 — Security Hardening, Advanced Workloads, TetraKernel, Dashboard, Genuine Tetra-Lang Integration

Implementation work completed and verified:

- [x] **M9 Security Hardening:** TMP replay/gap/session/recipient/version validation in `TmpChannel`; bounded MessagePack encode/decode and zip-bomb-safe decompression; arbitrary-byte decode and malformed TLS frame regression tests; pairing structural validation and immediate desktop revocation (`revoke_device`) with E2E test; worker per-job memory/output/CPU budget enforcement; desktop budget derivation and oversized-result rejection; `ResourceBudgetManager::check_cpu_time`; unpinned-peer rejection retained.
- [x] **M10 Advanced Workloads:** added deterministic `tensor_reshape`, `tensor_slice`, `normalize_minmax`, `normalize_zscore`, `tensor_normalize`, `image_resize`, `image_filter` operations to executor + compiled-in workload registry (19 operations total); input validation, non-finite rejection, deterministic tests.
- [x] **M11 TetraKernel Integration:** added `tetramesh-runtime/src/tetrakernel.rs` with optional dynamic loading (Unix `dlopen`), kill-switch (`TK_DISABLE`/`TK_ENABLE`), version/ABI verification, safe wrappers for arena/ring/memo/coalesce/batch/telemetry, AVX2 feature detection, software fallback, and executor deterministic memoisation; verified against the unmodified `tetra_kernel/build/libtetrakernel.so`; Android capabilities report TetraKernel availability/version/AVX2.
- [x] **M12 Advanced PhaseLink Dashboard:** real Linux procfs local telemetry (system/process CPU, RSS/available memory, network rates) with parsers/tests; RecoveryManager-backed recovery history in dashboard state + new React `RecoveryHistory` panel; connection revoke command + UI button; workload input encoding selector (text/data URI); responsive CSS; live fold-handle counts in Phase Explorer.
- [x] **Genuine Tetra-Lang integration (Objective A/B):** `resources/tetramesh_tetra_phase.tetra` compiled at build time by the unmodified Tetra-Lang compiler (`Parser`/`TypeChecker`/`CodeGenerator`) in `tetramesh-core/build.rs`; generated Rust wrapped by `TetraPhaseRuntime` (phase transitions, phase-local memory, phase-bound fold/unfold with explicit mismatch error, labeled superpose); used in desktop remote-job handle lifecycle and Android worker JobSubmit verification; documented in Section 4.8 without removing existing content.
- [x] Verification: workspace tests **188 passed, 0 failed** (transport 40, runtime 35, scheduler 34, android 40, desktop 33 + E2E 3, core 3 + bin 0); TetraMesh workspace crates clippy-clean (`cargo clippy --workspace --all-targets`; unmodified Tetra-Lang build dependency emits its own pre-existing warnings).
- [ ] **Blocked (environment):** physical Android device / ADB / NDK; `cargo-audit` not installed; desktop `node_modules` absent (frontend build not run); Android Gradle build not run (no SDK/gradle).

### Revision 2.9 — End-to-End MVP (M8 implemented; hardware/audit gates blocked)

Implementation work completed and verified (`cargo build --workspace`, `cargo test --workspace`, `cargo clippy --workspace --all-targets` all clean):

- [x] Completed the MVP workload allowlist in `tetramesh-runtime::executor`: added `matrix_mul`, `matrix_add`, `vector_dot`, `vector_norm`, `blake3`, `sha256_batch` with deterministic little-endian formats and validation.
- [x] Added QR pairing payloads (`tetramesh-transport/src/pairing.rs`): device id/name, certificate DER, SHA-256 fingerprint, optional endpoint; fingerprint is recomputed and verified before `TrustStore::pin`.
- [x] Implemented real mutual TLS + TMP session plumbing (`tls.rs`, `session.rs`): exact-pin rustls verifiers (no CA hierarchy), ALPN `tmp/1.0`, framed TMP `TmpChannel` with request/reply and sequence numbers; tests prove mutual auth and unpinned-peer rejection.
- [x] Wired desktop coordinator (`tetramesh-desktop`): identity/trust store, pairing methods, `connect_remote_worker` (Wi-Fi/TCP) and `connect_remote_worker_usb` (ADB forward), TMP Hello/capability negotiation, scheduler registration, remote job dispatch with BLAKE3 checksum + deterministic output verification, independently measured speedup, live connection/resource/transport dashboard state, Tauri pairing/connect commands.
- [x] Wired Android worker (`tetramesh-android`): identity/trust store, pairing methods, measured capabilities, shared `run_job` path, TLS/TMP listener (Hello, capabilities, JobSubmit→Accept→Result/Reject, heartbeat, resource telemetry), JNI + Kotlin bridge methods for listener/pairing.
- [x] Scheduler honours explicit `ExecutionMode` via `submit_job_with_mode`; USB transport uses configured ADB serial and real connection health.
- [x] Added real-TLS loopback E2E integration test (`crates/tetramesh-desktop/tests/e2e_remote.rs`): two-way QR pairing → capability negotiation → remote `matrix_mul` → checksum verification → measured speedup; plus unpinned-desktop rejection.
- [x] Verification: workspace tests **163 passed, 0 failed** (transport 34, runtime 27, scheduler 34, android 39, desktop 27 + E2E 2); `cargo clippy --workspace --all-targets` clean.
- [ ] **Blocked (environment):** physical Android device / ADB / NDK for the real two-device USB run and on-device Gradle build; `cargo-audit` tool not installed (package installation requires approval); desktop frontend build not run (`node_modules` absent).

### Revision 2.8 — TLS 1.3 Mutual Authentication & Device Identity (M8 groundwork, part 2)

Implementation work completed in this revision (`cargo build -p tetramesh-transport` and `cargo build --workspace` clean):

- [x] Added `crates/tetramesh-transport/src/identity.rs` — the single source of truth for device identity and certificate pinning (Sections 36.3-36.4):
  - [x] `DeviceIdentity::generate(device_id)` — generates a per-device `Ed25519` key pair and a self-signed X.509 certificate (DER) whose `CN` embeds the device id, with a 365-day validity window (Section 36.4 steps 1, 6).
  - [x] `CertFingerprint` — the SHA-256 certificate fingerprint used for pinning, the QR pairing payload, and the UI, rendered as colon-separated uppercase hex (Section 36.4 steps 2-3).
  - [x] `TrustStore` — the pinned-peer store keyed by fingerprint with immediate `pin`/`revoke` semantics (no CA hierarchy; exact-match trust, Section 36.3 `trusted_peers`, Section 36.4 step 5).
  - [x] Unit tests: distinct identities, stable fingerprint, pin/verify, immediate revocation, and unpinned-certificate rejection.
- [x] Rewrote `crates/tetramesh-transport/src/tls.rs` for **real** mutual authentication, replacing the previous `with_no_client_auth()` on both sides (which was server-auth-only and contradicted ADR-003):
  - [x] Server side now uses `with_client_cert_verifier(Arc::new(AllowAnyAuthenticatedClient::new(root_store)))` so a client certificate is **required and verified** against the pinned peers (the root store contains only pinned self-signed peers, so effectively only pinned peers pass).
  - [x] Client side now uses `with_client_auth_cert(cert_chain, key)` so this device also **presents** its certificate (mutual auth).
  - [x] `TlsConfig::new` now takes the local identity's certificate/key plus a `&TrustStore` (was a bare `Vec<Certificate>`), building both configs from the pinned set.
  - [x] ALPN is negotiated as `tmp/1.0` on both sides (`ALPN_TMP`).
  - [x] `verify_peer_certificate` now performs an exact SHA-256 fingerprint comparison against the pinned set rather than a raw `Vec` equality.
  - [x] Unit tests: mutual-auth config builds with the expected ALPN, accepts a pinned peer, and rejects an unpinned (attacker) certificate.
- [x] Wired the new module into `crates/tetramesh-transport/src/lib.rs` (`pub mod identity; pub use identity::*;`).
- [x] Added dependencies to `crates/tetramesh-transport/Cargo.toml`: `rcgen = "0.12"` (certificate generation; `rustls` 0.21-compatible), `sha2 = "0.10"` (fingerprints), and `time = { version = "0.3.6", default-features = false }` (certificate validity dates, matching rcgen's own pin).
- [x] Also restored the `[package]` section of `crates/tetramesh-transport/Cargo.toml` after an edit clobbered it (the manifest header had been accidentally removed).
- [x] Verification: `cargo build -p tetramesh-transport` clean; `cargo build --workspace` clean.
- [ ] **Still outstanding for M8 (End-to-End MVP):** the two-device USB QR-pairing flow that *calls* `DeviceIdentity::generate` + `TrustStore::pin` and exchanges the fingerprint via the QR payload; the desktop↔worker remote dispatch wiring (currently `DesktopApp::submit_job` executes locally only and `upsert_remote_resource` is a placeholder); the transport/call-site migration to the new `TlsConfig::new(cert, key, &trust_store)` signature; the remaining clippy warnings; and a clean `cargo audit`. M8 remains **Not started** until the full two-device matrix-multiply path is verified end-to-end.

### Revision 2.7 — MVP Hardening Pass (M8 groundwork)

Implementation work completed and verified in this revision (workspace builds clean; all workspace tests pass):

- [x] Fixed the `tetramesh-desktop` compile errors that blocked `cargo build --workspace`:
  - [x] Added `JobRow` to the `crate::dashboard` import set in `app.rs` (the struct fields and history/queue rows referenced the type without importing it).
  - [x] Resolved two `E0502` borrow conflicts (`record_phase_error` and the `submit_job` failure branch) by computing `phase_name(inner.phase)` / `short_id(...)` into locals before the mutable `phase_errors.push`, instead of calling them inside the `format!` while `inner` was mutably borrowed.
  - [x] Implemented `std::fmt::Display` (and `std::error::Error`) for `tetramesh_core::JobError`, so the desktop error path can format it with `{e}`.
- [x] Fixed a pre-existing failing test: `dashboard::tests::input_source_data_uri_decodes_base64` used the wrong base64 for `"TetraMesh"` (`VGV0cmFvZXNo`, which decodes to `"Tetraoesh"`); corrected to `VGV0cmFNZXNo`.
- [x] Fixed the workspace manifest: moved `resolver = "2"` from the (invalid) `[workspace.package]` table to the `[workspace]` table, removing two cargo warnings.
- [x] Reduced clippy noise across the workspace:
  - [x] `crates/tetramesh-transport/src/tmp/messages.rs` — documented and allowed `clippy::large_enum_variant` on `TmpBody` (boxing would change the MessagePack wire format).
  - [x] `crates/tetramesh-transport/src/transport.rs` — removed unused `DeviceInfo`/`SessionId` imports and added scoped `#[allow(dead_code)]` to `TransportManager`/`TransportSelector`/`FailoverHandler`/`HealthChecker` (their multi-transport failover state is modelled for Section 32 but only partially exercised in the MVP path).
  - [x] `crates/tetramesh-transport/src/tls.rs` — removed the unused `std::sync::Arc` import.
  - [x] `crates/tetramesh-transport/src/usb.rs` — changed `.args(&[...])` to `.args([...])` in the two ADB command invocations (needless borrow).
  - [x] `crates/tetramesh-runtime/src/audit.rs` — documented and allowed `clippy::too_many_arguments` on `AuditTrail::record`.
  - [x] `crates/tetramesh-android/src/app.rs` — the parsed `priority` field of the `submitJob` request is now recorded on the private `JobHistoryRow` (was dead), so it is consumed for on-device diagnostics while preserving the JSON contract.
- [x] Verification: `cargo build --workspace` clean; `cargo test --workspace` passes (core, transport, runtime, scheduler, desktop, android suites all green). Remaining clippy warnings (transport traits, android/scheduler nits) are catalogued for the M8 "no clippy warnings" acceptance gate.
- [ ] **M8 (End-to-End MVP) not yet complete:** the two-device USB QR-pairing → matrix-multiply → verified-speedup integration path, the desktop↔worker remote dispatch wiring, and the TLS 1.3 *mutual*-auth handshake (the current `tls.rs` uses `with_no_client_auth()` on both sides) still need to be implemented before M8 can be checked off.

### Revision 2.6 — Android App (M7, complete)

Implementation work completed in this revision:

**Native crate (`crates/tetramesh-android`, Layer D worker role)** — builds clean and its unit tests pass on the host:

- [x] Added the `tetramesh-android` crate to the workspace, matching the Section 41 repository layout:
  - [x] `app.rs` — `AndroidWorkerApp`, the native worker backend the JNI bridge operates on. Owns the session, the `WorkloadExecutor` (Layer D deterministic execution with BLAKE3 verification), the Section 22 resource guards, and the Shizuku `PermissionBridge`. `submit_job` validates the operation against the compiled-in allowlist (ADR-008), applies the resource admission check, executes, and returns a JSON `SubmitOutcome` (`completed`/`rejected`/`unknown_operation`/`error`). All string entry points exchange JSON so the Kotlin `TetraMeshBridge` has a single serialisation boundary (Section 21.3). The `update_resources` fallback no longer fabricates a `healthy` verdict: a serialisation failure yields an explicit `{"verdict":"error",...}` envelope, honouring Section 26.2 rule 1 (never render unknown as healthy).
  - [x] `shizuku.rs` — the optional Shizuku PermissionBridge contract (Sections 15-19): the `ShizukuMode` operating modes and lifecycle state machine (Sections 16.1, 18.1) with DEGRADED fallback after `MAX_RECONNECT_ATTEMPTS` (Section 18.4); the `BridgeResult<T>` result type and `TelemetryApi` gating that mirrors the Section 17.1 capability matrix; the `CapabilityBoundary` that exhaustively denies file-system, network-manipulation, app-install, screen-capture, input-injection, location, contacts, SMS, calls, camera, microphone, and arbitrary-shell access (Sections 15.4, 19.1); the bounded, local-only `ShizukuAuditTrail` (Section 15.5, never transmitted to a remote device per Section 19.2); and the `SHIZUKU_DISABLE` environment kill-switch (Section 19.2 rule 8).
  - [x] `resources.rs` — `AndroidResourceGuards` (Section 22.2): battery floor 15%, memory pressure 85% / critical 95%, thermal headroom 0.3 / 0.1, `max_concurrent_local_jobs` 2. `evaluate()` (Section 22.4) returns `Healthy`/`Degraded`/`Suspend`; `admit_job()` rejects CPU-bound jobs under thermal/memory pressure while still admitting lightweight ones (Section 22.3); `must_abort()` fires on memory > 95% or thermal headroom < critical. The thermal signal uses Shizuku headroom when STANDARD+ is available and the public `ThermalState` enum otherwise (Section 17.2).
  - [x] `jni_bridge.rs` — the Section 21.3 JNI entry points `Java_com_romainlabs_tetramesh_TetraMeshBridge_{initialize, submitJob, cancelJob, getStatus, shutdown, updateShizuku, updateResources}` delegating to a `NativeBridge` driver, plus the shared Tokio runtime. The `jni` crate is an optional dependency behind the `jni-bridge` feature; the pure-Rust driver is always compiled and host-tested.
  - [x] `Cargo.toml` — `crate-type = ["cdylib", "lib"]` so the Android target produces `libtetramesh.so` while host builds remain testable.
- [x] Added `PartialEq, Eq` to the transport-layer `ShizukuMode` (`crates/tetramesh-transport/src/tmp/messages.rs`), matching `ThermalState`, so the Android crate can compare wire modes without a parallel enum.
- [x] Verification: `cargo build -p tetramesh-android` clean; `cargo test -p tetramesh-android` — Shizuku (11), resource-guard (9), worker-backend (14 incl. the resource-verdict fallback), JNI-driver (5) tests pass (38 total).

**Kotlin application (`android/`, Section 41)** — written to mirror the native JSON boundary and the Section 20/22 policies:

- [x] `TetraMeshBridge.kt` (Section 21.3) — the JNI bridge object: `external fun` declarations matching the native `Java_com_romainlabs_tetramesh_TetraMeshBridge_*` symbols, a generic `Promise<T>` result (`Resolved`/`Rejected`), the `@Serializable` DTOs (`NativeConfig`, `ShizukuProbe`, `JobRequest`, `SubmitOutcome` subtypes, `WorkerStatus`, `ResourceReading`, `ResourceVerdict`), and the JSON encode/decode helpers. All native calls are dispatched onto `Dispatchers.IO`.
- [x] `MainActivity.kt` (Section 21.1) — the single Compose host: requests `POST_NOTIFICATIONS` (Android 13+) and starts the foreground worker service; hosts a `NavHost` with a bottom `NavigationBar` for the Dashboard, Permission Centre, and Settings destinations.
- [x] `TetraMeshWorkerService.kt` (Section 21.4) — the foreground service (type `dataSync`) that keeps the native worker alive at VISIBLE priority: builds the ongoing notification, probes Shizuku, initialises the native runtime with `NativeConfig`, and runs the Section 22.4 resource-guard refresh loop.
- [x] `TetraMeshApplication.kt` (Section 21.1) — `@HiltAndroidApp` entry point owning the locally-generated (never hardware-derived) device id and the user device name.
- [x] `resources/ResourceProtectionManager.kt` (Section 22.4) — reads battery %, charging state, battery-saver mode, thermal state (`PowerManager.getCurrentThermalStatus()`), memory usage, and Shizuku mode/headroom; forwards the reading to the native guards via `updateResources`.
- [x] `shizuku/PermissionBridge.kt` (Sections 15-18) — optional Shizuku probe (`pingBinder`, `checkSelfPermission`, `requestPermission`), binder-death and permission-result listeners, and STANDARD/ADVANCED mode resolution; degrades to `unavailable` when Shizuku is absent (never an error).
- [x] `ui/dashboard/` (Sections 21.2, 26-31) — `DashboardViewModel` (lifecycle-aware `StateFlow`, IO-dispatched native calls) and `DashboardScreen` rendering the worker status card, job-submission card, and last-result card. Every unmeasured field renders as "Unknown", never as zero or healthy (Section 26.2).
- [x] `ui/permissions/` (Section 20) — `PermissionCentre` (the full Section 20.3 matrix, `checkAll`, `explainWhyNeeded`) and `PermissionCentreScreen` with an explicit greyed-out NEVER section and revoke-via-settings actions.
- [x] `ui/settings/` (Section 22.5) — `SettingsScreen` for the device name and resource-protection overrides (battery floor, memory ceiling) with the required warning acknowledgement before weakening protection.
- [x] `ui/theme/Theme.kt` — Material 3 theme with the shared status colours (healthy/degraded/suspend/unknown), so the three screens agree on meaning (Section 27.2).
- [x] Gradle build files (`android/build.gradle.kts`, `android/app/build.gradle.kts`, `android/settings.gradle.kts`, `android/gradle.properties`) with Compose, Lifecycle, Navigation Compose, Hilt, kotlinx.serialization, Shizuku, and coroutines dependencies; and `AndroidManifest.xml` declaring exactly the Section 20.3 permission matrix (with `tools:node="remove"` for the NEVER category) plus the `TetraMeshApplication`, `MainActivity`, `TetraMeshWorkerService`, and `ShizukuProvider` components.
- [x] Android resources: `strings.xml`, `themes.xml` (`Theme.TetraMesh`), the `ic_tetramesh` notification vector, and the adaptive launcher icon (`mipmap-anydpi-v26/ic_launcher.xml` + foreground/background drawables).
- [ ] **Deferred (environment-dependent):** cross-compilation of `libtetramesh.so` via `cargo-ndk` and an on-device build require an Android SDK/NDK toolchain that is not present in this workspace; the Gradle/Kotlin sources are complete and ready to build once the SDK is installed.

### Revision 2.5 — Desktop App / PhaseLink Dashboard (M6)

Implementation work completed and verified in this revision (workspace builds clean; all unit tests pass):

- [x] Added the `tetramesh-desktop` crate (Layer F) matching the Section 41 repository layout:
  - [x] `dashboard.rs` — the full PhaseLink Dashboard data model (Sections 26-31): `DashboardState`, `SessionStats`, `PhaseExplorerState`, `ResourceMonitorState` (with hex-enumerated `cpu_core_slots`/`job_slots`, Section 29.5), `WorkloadControlState`, `ConnectionControlState`, `AdaptiveTransportState`, `JobSubmissionForm`, and the error type. Every genuinely-unknown field is `Option<T>` and serialises to `null` so the frontend can render an explicit "Unknown" state (Section 26.2).
  - [x] `app.rs` — `DesktopApp`, the dashboard backend. Owns the session, the phase engine trail (Section 28.4), the `WorkloadExecutor` (local "same binary" execution, Section 24.2), and the `PhaseLinkScheduler`. `submit_job` validates the operation against the compiled-in allowlist (ADR-008), enqueues through the bounded scheduler queue, executes deterministically, verifies the output checksum, and records a *measured* speedup — never an estimate (Section 26.2).
  - [x] `tauri_commands.rs` — the Section 24.3 command surface (`initialize_tetramesh`, `submit_job`, `get_dashboard_state`, `cancel_job`) as pure-Rust `*_impl` functions plus `#[tauri::command]` wrappers gated behind `tauri-app`.
  - [x] `tray.rs` — the system-tray menu model (Section 25.5).
  - [x] `main.rs` — the Tauri entrypoint, gated behind the `tauri-app` feature so the workspace builds on CI machines without the platform WebView libraries.
- [x] Added a React + TypeScript + D3 frontend under `desktop/src` (Sections 26.4, 41):
  - [x] Components `PhaseExplorer`, `ResourceMonitor`, `WorkloadControl`, `ConnectionControl`, `AdaptiveTransport`, `MainDashboard`, plus the `HexSlots` hexagonal-enumeration grid.
  - [x] `hooks/useDashboardState` polls `get_dashboard_state` at the Section 26.4 10Hz cadence and discards out-of-order snapshots via the monotonic `snapshot_seq`.
  - [x] `lib/tauri.ts` wraps the four `invoke` commands; `lib/types.ts` mirrors the Rust model; `lib/format.ts` renders the explicit "Unknown" state for `null` values.
- [x] Added the `desktop/src-tauri` Tauri configuration (`tauri.conf.json`, `Cargo.toml`, `build.rs`, `src/main.rs`) and the Vite/TypeScript build config (`package.json`, `tsconfig.json`, `vite.config.ts`).
- [x] Added `PhaseLinkScheduler::complete_job`/`reap_finished` (Section 6.6) so a long-lived desktop session removes terminal-state jobs from the bounded queue instead of eventually hitting capacity backpressure; wired into the desktop submit/cancel paths.
- [x] Verification: `cargo build --workspace` clean; `cargo test --workspace` passes (desktop backend tests included); `cargo clippy -p tetramesh-desktop` clean.

### Revision 2.4 — Wi-Fi Transport (M5)

Implementation work completed and verified in this revision (workspace builds clean; all unit tests pass):

- [x] Implemented real mDNS discovery in `tetramesh-transport` (`wifi.rs`, Section 12.2) using the [`mdns-sd`](https://crates.io/crates/mdns-sd) crate (`async` feature):
  - [x] `WiFiDiscovery::publish()` registers a `_tetramesh._tcp.local.` service with `addr_auto` enabled and a TXT record carrying `device_id`, `device_name`, `platform`, and `version`; `unpublish()`/`shutdown()` tear it down gracefully.
  - [x] `WiFiDiscovery::browse()` performs a bounded, one-shot browse of the service type, collecting `ServiceResolved` events and dropping `ServiceRemoved` instances; `resolve_device()` finds a specific peer by `DeviceId`.
  - [x] `service_from_resolved()` maps an `mdns_sd::ResolvedService` to a `DiscoveredService`, preferring non-loopback IPv4 addresses and tolerating a missing TXT `device_id`.
  - [x] `new_with_ports()` binds the daemon to a custom UDP port for test isolation.
- [x] Wired discovery into `WiFiTransport` (Sections 12.2-12.4):
  - [x] `start_listening()` binds a `TcpListener` (default random high port) and records the bound port used for advertisement; `publish_service()`/`unpublish_service()` drive mDNS.
  - [x] `browse_services()` exposes the discovery window to callers; `resolve_peer()` resolves a peer's socket address, preferring a manually configured IP:port (Section 12.4, Risk R7) before falling back to mDNS.
  - [x] `Transport::connect()` now resolves the target through `resolve_peer()` and then opens a TCP + TLS 1.3 mutual-auth connection (Section 12.3), replacing the previous placeholder that always failed.
  - [x] `is_healthy()` now reflects real connection-table membership.
- [x] Added mDNS TXT-key and service-type constants (`TETRAMESH_SERVICE_TYPE`, `TXT_DEVICE_ID`, `TXT_DEVICE_NAME`, `TXT_PLATFORM`, `TXT_VERSION`) and `DEFAULT_DISCOVERY_TIMEOUT` (Open Question Q4).
- [x] Added the `mdns-sd` dependency and an `mdns-integration` feature gating an end-to-end publish→browse loopback test (skips its assertions when the environment cannot deliver local multicast, documenting Risk R7 honestly).
- [x] Verification: `cargo test -p tetramesh-transport` — 18 tests pass; with `--features mdns-integration` — 19 tests pass; `cargo build --workspace` clean; full workspace tests pass (runtime 22, scheduler 33, transport 18).

### Revision 2.3 — Scheduler / PhaseLink (M4)

Implementation work completed and verified in this revision (workspace builds clean; all unit tests pass; `tetramesh-scheduler` is clippy-clean):

- [x] Implemented the PhaseLink scheduler (Sections 06, 5.2) with a full scheduling pipeline:
  - [x] `scheduler.rs` — `PhaseLinkScheduler` owns the `WorkerRegistry`, `CapabilityBroker`, `WorkloadRegistry`, and `JobQueue`, and produces `SchedulingDecision`s. Added `QueuePolicy` (`Priority`, `Fifo`, `FairShare`), bounded queue with capacity backpressure (Section 6.6), job cancellation, and dispatch-order scheduling.
  - [x] Priority aging (`AGING_INTERVAL`/`AGING_STEP`) for starvation freedom (Section 6.6); FIFO tie-breaking by monotonic sequence.
  - [x] `pick_target` selects the best admissible remote worker by cost-model speedup, honouring `LocalOnly`/`RemoteOnly` overrides, and falls back to local execution or a `Reject` with a reason.
  - [x] Per-job retry (`retry_job`) with a `RetryPolicy` (exponential backoff), bounded by `job.retry_budget` ∩ policy max (Section 5.7).
- [x] Completed the cost model (`cost_model.rs`, Sections 6.1-6.4):
  - [x] Full cost formula: `L_cost`, `transfer_overhead`, `queue_delay`, `R_cost`, `D_cost`, and speedup (Section 6.2).
  - [x] Reused the wire `Architecture`/`ThermalState`/`ExecutionMode` types (single source of truth) instead of parallel enums.
  - [x] Complete `should_reject_remote` rules (Section 6.4): battery `< 15%`, thermal `≥ Throttling`, insufficient memory (`remote_memory_available < job budget`), reliability `< 0.5`, and operation not in the remote allowlist.
  - [x] Decision thresholds (Section 6.3) with `LocalOnly`/`RemoteOnly` user overrides taking precedence.
- [x] Completed the capability broker (`capability.rs`, Sections 7.4-7.6):
  - [x] Weighted capability score (`cpu_match` 0.30, `memory_match` 0.25, `ops_support` 0.20, `trust_history` 0.15, `battery_safety` 0.10) with the ≥ 0.60 dispatch threshold.
  - [x] `negotiate()` performs TTL-based freshness checking (`max_age`) and verdicts; `can_execute_job()` applies the hard admissibility rules.
  - [x] Cache eviction at `max_entries`, `invalidate()`, and `record_capability_failure()` for historical downgrade (Section 7.4).
- [x] Added `worker.rs` — the `WorkerRegistry` (Section 5.2): register/deregister, heartbeat health-check with a stale timeout, `query_by_capability`, active-job tracking, and an exponential moving-average `reliability_score` feeding both the cost model and capability trust.
- [x] Completed the workload registry (`workload.rs`, Sections 8.1-8.6):
  - [x] Registry JSON (`resources/workload_registry.json`) is now **compiled into the binary** via `include_str!` (ADR-008) and loadable through `WorkloadRegistry::load_embedded()`.
  - [x] BLAKE3 `registry_integrity_hash` computed at load time and verifiable via `verify_integrity()` (Section 8.6).
  - [x] `validate_job()` enforces the operation's `max_input_size_bytes` and max estimated output (Section 8.4).
- [x] Added `blake3` and `thiserror` dependencies to `tetramesh-scheduler`.
- [x] Verification: `cargo test -p tetramesh-scheduler` — 33 tests pass; `cargo clippy -p tetramesh-scheduler` — no warnings; `cargo build --workspace` clean; `cargo test --workspace` passes (runtime 22, scheduler 33, transport 10).

### Revision 2.2 — Native Runtime (M2) & TMP Codec/Framing (M3)

Implementation work completed and verified in this revision (workspace builds clean; all unit tests pass):

- [x] Added `tetramesh-runtime` crate (Layer D) matching the Section 41 repository layout:
  - [x] `executor.rs` — `WorkloadExecutor`, `OperationRegistry`, and the compiled-in operation allowlist (ADR-008). Implements the MVP operations from Section 8.3: `sha256`, `checksum_verify`, `gzip_compress`/`gzip_decompress`, `zlib_compress`/`zlib_decompress`. Deterministic output with BLAKE3 checksums (Section 36.5).
  - [x] `resources.rs` — `ResourceBudgetManager` enforcing per-job memory/CPU/output caps (Section 36.5), battery floor and thermal-critical suspension (Section 33.4), and the `ResourceSnapshot` metrics model (Section 35.5).
  - [x] `security.rs` — `SecurityBroker` with trust scoring, automatic peer downgrade/block (Section 36.6), input-size validation, and checksum verification.
  - [x] `recovery.rs` — `RecoveryManager` implementing failure classification, the recovery state machine, per-job retry/backoff (`JobRecoveryState`), and the recovery audit (Section 33).
  - [x] `audit.rs` — `AuditTrail` implementing `AuditEntry`/`AuditCategory` etc. (Section 35.7) with FIFO capacity, retention pruning, and JSON export.
- [x] Restructured TMP into the architecturally-specified `tmp/` module directory (Section 41):
  - [x] `tmp/messages.rs` — the TMP message and body types (moved from `tmp.rs`).
  - [x] `tmp/codec.rs` — MessagePack serialisation (via `rmp-serde`) with optional zlib compression (Section 14.5).
  - [x] `tmp/framing.rs` — 4-byte big-endian length-prefixed framing (Section 14.8) with async `FrameReader`/`FrameWriter` and a defensive `MAX_FRAME_LEN` guard.
- [x] Wired the TMP codec + framing into `send`/`receive` of the USB (`usb.rs`), Wi-Fi (`wifi.rs`), and Bluetooth (`bluetooth.rs`) transports. Each transport now splits its TLS stream into read/write halves and serialises/frames real TMP messages instead of returning `NotAvailable("Not implemented")`.
- [x] Added `PartialEq, Eq` to `ThermalState` (transport) to support budget checks.
- [x] Added `crates/tetramesh-runtime` to the workspace `members` list.
- [x] Verification: `cargo build --workspace` clean; `cargo test --workspace` passes — runtime (22), transport (10), scheduler (8) tests.

### Revision 2.1 — Bluetooth Mesh & Numbering Reconciliation

Work completed and verified in this revision:

- [x] Added Section 13 "Bluetooth Mesh Communication" (BLE/GATT mechanism, mesh cluster formation, transport properties, security, disconnection handling, concurrent-transport benefits, transport toggle configuration).
- [x] Shifted "TetraMesh Protocol (TMP)" to Section 14 and added `transport_type` to `TmpHeader`, `MULTICAST` flag, mesh body variants (`MeshJoin`, `MeshLeave`, `MeshBroadcast`, `MeshRouteUpdate`), and error codes `MESH_ERROR` (0x0E) and `TRANSPORT_UNAVAILABLE` (0x0F).
- [x] Documented simultaneous use of USB, Wi-Fi, and Bluetooth via user toggles (any combination; full mesh cluster).
- [x] Renumbered Shizuku sections to 15–19 and all subsequent sections through 46.
- [x] Updated Table of Contents to reflect the new section ordering (01–46).
- [x] Corrected in-text cross-references after the +1 section shift:
  - [x] `03_system_architecture.md`: Layer C → Sections 10-14; Layer D → Sections 20-25; Layer E → Sections 15-19, 36; Layer F → Sections 26-31.
  - [x] `05_compute_fabric.md`: FailureRecoveryManager → Section 33.
  - [x] `10_tetrakernel_desktop.md`: Windows reference → Section 24.1.
  - [x] `12_advanced_features.md`: multi-coordinator research → Section 43.
  - [x] `13_data_security_privacy.md`: protocol-layer validation → TMP Section 14.
  - [x] `14_engineering.md`: repository layout comments (models → 35, protocol/tmp → 14, recovery → 33, JNI → 21, shizuku → 15-19, dashboard → 26-31, permissions → 20, PermissionBridge → 15, ResourceProtectionManager → 22).
  - [x] `15_roadmap_risk.md`: Section 45 self-consistency/honesty/gap checks updated to the new numbering; section count corrected to 46.
- [x] Regenerated `Tetra_Mesh__Architecture.md` from `parts/` so the master document matches the modular source.
- [x] Synchronised Rust implementation with the architecture: added `bluetooth.rs` transport, mesh routing, `Job`/`WorkerId`/`OutputSchema` core models, and reconciled `TransportType` across crates; workspace builds and all unit tests pass.

### Revision 2.0 — Initial Implementation-Ready Release

- [x] Authored Sections 01–45 (executive summary, repository audit, system architecture, phase computation, compute fabric, scheduler, capability broker, workload registry, AI extension, secure transport, USB, Wi-Fi, Shizuku, Android, TetraKernel/desktop, dashboard, advanced features, data models, security, privacy, engineering, milestones, ADRs, validation, risk register).

---

## END OF DOCUMENT

**Document:** Tetra_Mesh__Architecture.md  
**Revision:** 2.23
**Author:** Daniel Harding, Roman AI Labs  
**Status:** Architecture Design — Implementation-Ready  
**Sections:** 01–46 (Complete)  
**Pages:** This document spans 46 sections covering the complete architecture of TetraMesh.

---


