## 01. Executive Summary

### 1.1 Product Vision

TetraMesh is a secure, bidirectional distributed computing platform connecting a PC (Windows or Linux) and an Android device over USB or Wi-Fi. Either device may act as Coordinator, Worker, or both. The system intelligently distributes supported computational workloads between connected devices, with real-time visualisation of available, reserved, and actively utilised resources via the premium **PhaseLink** dashboard.

### 1.2 Intended Users

- **Researchers** requiring cross-device compute for numerical workloads
- **Developers** building AI/ML preprocessing pipelines across desktop and mobile
- **Performance engineers** exploring heterogeneous compute distribution
- **Privacy-conscious users** who want local-only distributed computing without cloud dependency
- **Advanced Android users** who may optionally leverage Shizuku for enhanced device telemetry

### 1.3 Core Functionality: MVP vs Final

| Capability | MVP | Final |
|-----------|-----|-------|
| USB communication (ADB forward) | ✅ | ✅ |
| Wi-Fi communication (TLS 1.3) | ✅ | ✅ |
| Bidirectional job dispatch | ✅ | ✅ |
| Secure device pairing | ✅ | ✅ |
| Matrix multiplication | ✅ | ✅ |
| Vector arithmetic | ✅ | ✅ |
| Checksum operations | ✅ | ✅ |
| Compression/decompression | ✅ | ✅ |
| Image preprocessing | — | ✅ |
| Tetra phase orchestration | ✅ | ✅ |
| TetraKernel acceleration (optional) | — | ✅ |
| Shizuku PermissionBridge (optional) | — | ✅ |
| AI preprocessing workloads | — | ✅ |
| Multi-device topology | — | ✅ |
| Consumer USB (non-ADB) | — | ✅ |

### 1.4 Technical Approach

1. **Tetra-Lang phase system** as the execution orchestration abstraction — a software-defined lifecycle state machine, NOT a physical 4D claim
2. **Rust** as the cross-platform native runtime (desktop + Android NDK)
3. **Kotlin / Jetpack Compose** for Android UI
4. **Tauri** for desktop UI (Windows and Linux)
5. **TLS 1.3** with mutual authentication for all network transport
6. **Explicit workload allowlist** — no arbitrary code execution
7. **Optional TetraKernel** for phase-scoped arenas, zero-copy IPC, deterministic memoisation
8. **Optional Shizuku** for enhanced Android device telemetry (never required for core functionality)

### 1.5 Security Model

- No root requirement on any platform
- No cloud dependency for basic operation
- No arbitrary remote execution — only allowlisted compute operations
- TLS 1.3 mutual authentication on all network paths
- ADB authorisation is explicit, user-initiated, and auditable
- Shizuku capabilities are narrow, audited, and revocable
- All advanced Android operations require local user consent

### 1.6 Performance Objectives

- **USB throughput:** Target ≥ 80% of ADB forward theoretical bandwidth
- **Wi-Fi latency overhead:** < 5ms added by protocol framing (measured, not estimated)
- **Job dispatch latency:** < 50ms end-to-end for a null operation (local→remote→response)
- **Measured speedup:** `speedup = local_wall_time / distributed_wall_time`. Must exceed 1.0 to recommend remote execution
- **Resource overhead:** Desktop application RSS < 200 MB idle; Android native worker RSS < 128 MB

### 1.7 Major Engineering Challenges

1. **Cross-compilation pipeline:** Tetra → Rust → native binaries for x86_64 (Windows/Linux) and ARM64 (Android)
2. **Android NDK JNI boundary:** Safe, performant Rust↔Kotlin interop with proper error propagation
3. **Transport reliability:** Graceful handling of USB cable removal and Wi-Fi disconnection
4. **Scheduling correctness:** Proving remote execution is only recommended when measured benefit exceeds overhead
5. **Phase semantics mapping:** Honest mapping between Tetra-Lang's software phase dimension and application lifecycle states — without claiming physical 4D
6. **Shizuku security:** Narrow capability interface that cannot be exploited remotely

### 1.8 Research Contributions

- **Software-defined phase dimension as orchestration abstraction:** Using Tetra-Lang's phase system to model distributed compute lifecycle
- **Honest distributed computing claims:** Distinguishing resource sharing from resource pooling; measured performance only
- **Narrow-privilege Android integration:** A model for optional, user-controlled elevated capabilities via Shizuku
- **Phase-bound opaque payloads:** Using fold/unfold for session-scoped data handles in distributed systems

---
