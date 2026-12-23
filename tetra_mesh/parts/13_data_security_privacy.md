## 35. Data Models

### 35.1 Core Data Types

All types are serialised with MessagePack. Versioned schemas are validated at the protocol layer (TMP Section 14).

### 35.2 Device Identity

```rust
struct DeviceId(String);   // UUID v4, e.g., "a1b2c3d4-e5f6-7890-abcd-ef1234567890"

struct DeviceInfo {
    device_id: DeviceId,
    device_name: String,            // User-assigned, e.g., "Pixel 7"
    device_model: String,           // Hardware model, e.g., "Pixel 7 (panther)"
    platform: Platform,
    platform_version: String,
    tetra_runtime_version: SemVer,
}
```

### 35.3 Session

```rust
struct Session {
    session_id: Uuid,
    coordinator_id: DeviceId,
    created_at: Timestamp,
    current_phase: u32,
    phase_history: Vec<PhaseTransition>,
    workers: Vec<WorkerId>,
    state: SessionState,            // Active, Closing, Closed, Failed
    config: SessionConfig,
}

struct SessionConfig {
    execution_mode: ExecutionMode,
    transport_preference: TransportType,
    max_workers: u8,
    session_timeout: Duration,      // Default: 30 minutes idle
    heartbeat_interval: Duration,
}
```

### 35.4 Job

```rust
struct Job {
    job_id: Uuid,
    session_id: Uuid,
    phase_id: u32,
    originating_device: DeviceId,
    assigned_worker: Option<WorkerId>,
    operation: OperationId,
    input_checksum: [u8; 32],
    expected_output_schema: OutputSchema,
    priority: u8,
    resource_budget: ResourceBudget,
    execution_deadline: Duration,
    retry_budget: u8,
    state: JobState,
    created_at: Timestamp,
    phase_trail: Vec<PhaseTransition>,
    metadata: JobMetadata,
}

struct JobMetadata {
    category: OperationCategory,
    tags: Vec<String>,
    user_label: Option<String>,
}
```

### 35.5 Resource Metrics

```rust
struct ResourceSnapshot {
    device_id: DeviceId,
    timestamp: Timestamp,
    cpu: CpuMetrics,
    memory: MemoryMetrics,
    jobs: JobMetrics,
    network: NetworkMetrics,
    battery: Option<BatteryMetrics>,    // None for desktop
    thermal: ThermalMetrics,
    worker_reliability: f64,
}

struct CpuMetrics {
    available_pct: f32,
    core_count: u8,
    frequency_mhz: Option<Vec<u32>>,
    governor: Option<String>,
}

struct MemoryMetrics {
    total_bytes: u64,
    available_bytes: u64,
    tetramesh_rss_bytes: u64,
}

struct JobMetrics {
    active: usize,
    queued: usize,
    completed_total: u64,
    failed_total: u64,
}

struct NetworkMetrics {
    rx_bytes_s: f64,
    tx_bytes_s: f64,
    latency_ms: f64,
}

struct BatteryMetrics {
    percentage: u8,
    health: Option<BatteryHealth>,
    charge_cycles: Option<u32>,
    is_charging: bool,
}

struct ThermalMetrics {
    state: ThermalState,            // Normal, Warming, Throttling, Critical
    headroom: Option<f32>,          // Shizuku only: 0.0-1.0
}
```

### 35.6 Configuration

```rust
struct TetraMeshConfig {
    device: DeviceConfig,
    transport: TransportConfig,
    security: SecurityConfig,
    scheduler: SchedulerConfig,
    resources: ResourceConfig,
    ui: UiConfig,
    shizuku: Option<ShizukuConfig>,
    tetrakernel: TetraKernelConfig,
    logging: LoggingConfig,
}

struct SecurityConfig {
    certificate_dir: PathBuf,
    trusted_peers_dir: PathBuf,
    session_key_rotation_interval: Duration,  // Default: 60 minutes
    require_mutual_auth: bool,                 // Always true
    minimum_tls_version: TlsVersion,           // Always TLS 1.3
}
```

### 35.7 Audit Trail

```rust
struct AuditEntry {
    entry_id: Uuid,
    timestamp: Timestamp,
    session_id: Option<Uuid>,
    category: AuditCategory,
    severity: AuditSeverity,
    actor: AuditActor,
    action: String,
    details: serde_json::Value,
    result: AuditResult,
}

enum AuditCategory {
    Session,
    JobSubmission,
    JobExecution,
    Transport,
    Security,
    Permission,
    Shizuku,
    Recovery,
    Configuration,
}
```

---

## 36. Security Architecture

### 36.1 Threat Model

```
Threat actors:
  T1: Passive network observer (sniffs Wi-Fi traffic)
  T2: Active network attacker (MITM on local network)
  T3: Malicious TetraMesh peer (compromised device trying to join mesh)
  T4: Compromised Android app (tries to exploit Shizuku bridge)
  T5: Physical attacker (USB cable plugged into malicious device)
  T6: Malicious job submitter (submits crafted input to exploit worker)

Assets:
  A1: Job input/output data (confidentiality, integrity)
  A2: Device identity (prevent impersonation)
  A3: Session keys (prevent session hijacking)
  A4: Worker resources (prevent DoS through job exhaustion)
  A5: User privacy (battery, thermal, CPU data should not leak to remote)
```

### 36.2 Security Controls Matrix

| Threat | Control | Layer |
|--------|---------|-------|
| T1: Passive sniffing | TLS 1.3 AES-256-GCM encryption | Layer C |
| T2: MITM | Mutual TLS with certificate pinning | Layer C |
| T3: Malicious peer | Certificate pinning at pairing; trusted peer store | Layer C |
| T4: Compromised app | Shizuku narrow interface; audit logging; read-only | Layer E |
| T5: Physical USB | TLS over ADB forward (USB is just TCP); same mutual auth as Wi-Fi | Layer C |
| T6: Malicious job | Input schema validation; resource budget enforcement; sandboxed execution | Layer D, E |

### 36.3 Key Management

```rust
struct KeyMaterial {
    // Per-device long-term identity key pair
    device_cert: rustls::Certificate,
    device_key: rustls::PrivateKey,

    // Per-session ephemeral keys (TLS 1.3 handles this)
    // No long-term session keys stored

    // Peer certificate store (pinned at pairing)
    trusted_peers: HashMap<DeviceId, Vec<rustls::Certificate>>,

    // Session ticket key (rotated every 60 minutes)
    session_ticket_key: [u8; 32],
    session_ticket_rotated_at: Instant,
}
```

Key properties:
- **Device identity keys** generated at first launch; stored on disk (permissions: 0600).
- **Session keys** ephemeral; ECDHE per TLS 1.3; never stored to disk.
- **Peer certificates** exchanged out-of-band (QR code); pinned in the trusted store.
- **No CA infrastructure.** This is a deliberate choice for simplicity and security (no CA to compromise).

### 36.4 Certificate Lifecycle

1. **Generation:** `Ed25519` key pair + self-signed X.509 certificate. Generated once per device.
2. **Distribution:** Public certificate exchanged via QR code scan or manual fingerprint entry.
3. **Pinning:** Certificate stored in `trusted_peers/` directory. Fingerprint displayed in UI.
4. **Validation:** On every connection, the presented certificate is compared against the pinned store. No CA chain validation.
5. **Revocation:** User can revoke a peer from the trust store. Revocation is immediate.
6. **Expiry:** Certificates have a 365-day validity. Auto-renewed 30 days before expiry with user notification.

### 36.5 Sandboxing

Job execution is sandboxed at the application level (not OS-level sandboxing):

- **Input validation:** Schema-validated before job dispatch. Malformed input rejected.
- **Resource limits:** Per-job memory, CPU time, and output size caps enforced by `ResourceBudgetManager`.
- **No file system access:** Jobs operate on provided input buffers only. No file read/write.
- **No network access:** Jobs cannot initiate network connections. No side effects.
- **Deterministic output:** Jobs produce deterministic output for given input. This enables checksum verification.

### 36.6 Security Event Response

| Event | Response |
|-------|----------|
| Certificate mismatch | Reject connection; log; notify user |
| Auth failure | Reject connection; increment failure counter; rate-limit after 5 failures/minute |
| Sequence gap | Request retransmission; if persistent, terminate session |
| Checksum mismatch | Re-execute on different worker; log mismatch for audit |
| Repeated failures from same worker | Downgrade trust score; auto-block after threshold |
| Shizuku API abuse pattern | Disable Shizuku bridge; notify user; log |

### 36.7 Security Hardening Checklist

- [ ] All TLS cipher suites restricted to TLS 1.3 forward-secret only
- [ ] Certificate private keys with permissions `0600` (Linux/macOS) or equivalent Windows ACL
- [ ] No debug logging in release builds that leaks key material
- [ ] Session ticket keys zeroed on rotation
- [ ] Memory containing plaintext job data zeroed after result verification
- [ ] Stack canaries, PIE, RELRO enabled in release builds (via Cargo.toml)
- [ ] Dependency audit (`cargo audit`) in CI pipeline
- [ ] No `unsafe` Rust blocks without explicit safety justification comment

---

## 37. Privacy

### 37.1 Data Minimisation Principle

TetraMesh collects the MINIMUM data required for distributed computing. Every piece of transmitted data should be justifiable by a specific scheduling or execution function.

### 37.2 What Is Transmitted

| Data | Purpose | Retention |
|------|---------|-----------|
| Device ID (UUID) | Session routing | Session lifetime |
| Device name | UI display | Until unpair |
| Device model + OS version | Capability negotiation | Session lifetime |
| Operation ID | Job routing | Session + audit log |
| Job input data | The actual computation | Until job completion + 60s |
| Job output data | Result delivery | Until delivered to caller |
| Job checksum | Integrity verification | Until verification |
| Resource snapshot (summary) | Scheduling decisions | 60s TTL |

### 37.3 What Is NOT Transmitted

- ❌ Device location or IP geolocation
- ❌ User identity (no account, no email, no phone number)
- ❌ Contacts, SMS, call logs
- ❌ Browsing history
- ❌ Installed applications list
- ❌ Camera, microphone, or sensor data
- ❌ File system contents (only explicitly submitted job input)
- ❌ Battery health or charge cycles (remote only sees `battery_pct` integer)
- ❌ Thermal headroom float (remote only sees `thermal_state` enum)
- ❌ CPU governor or per-core frequency
- ❌ Any Shizuku-derived telemetry
- ❌ Session keys or certificate private keys

### 37.4 Local-Only Data

The following data is stored locally and NEVER transmitted:

- Shizuku audit log
- Full resource snapshots (summary only is transmitted)
- Certificate private keys
- Session ticket keys
- Recovery audit log
- User configuration preferences
- Detailed job input/output (cached for re-run, TTL: 1 hour)
- TetraKernel telemetry snapshots

### 37.5 Data Retention Policy

| Data | Location | Retention | Deletion Trigger |
|------|----------|-----------|-----------------|
| Session logs | Local disk | 30 days | Rolling deletion |
| Job history | Local disk | Last 500 jobs | FIFO eviction |
| Peer certificates | Local disk | Until revoked | User revocation |
| Audit trail | Local disk | 90 days | Rolling deletion |
| Capability cache | Memory | 60 seconds | TTL expiry |
| Job result cache | Memory | 60 seconds after delivery | TTL expiry |
| Cached input data | Memory/disk | 1 hour | TTL expiry |

### 37.6 User Controls

```
Settings → Privacy:
  □ Store job history locally     [✓]  (required for re-run)
  □ Store session logs            [✓]  (required for audit)
  □ Transmit device model info    [✓]  (required for compatibility)
  □ Transmit device name          [✓]  (displayed to peers)
  □ Crash reporting               [ ]  (opt-in only)
  □ Usage analytics               [ ]  (opt-in only)

  [Clear All Local Data]    — Deletes logs, history, cache (irreversible)
  [Export Audit Log]        — JSON export of all audit entries
```

### 37.7 GDPR / Privacy Regulation Considerations

- **No personal data collection.** TetraMesh does not collect email, name, account, or location data.
- **No cloud services.** All data remains on the user's devices. No telemetry is sent to Roman AI Labs.
- **No third-party SDKs.** The Android app includes no advertising, analytics, or tracking SDKs.
- **Right to access:** The user can export all local data via the Privacy settings screen.
- **Right to deletion:** "Clear All Local Data" permanently deletes all TetraMesh data.
- **No cross-border data transfer.** There is no server to transfer data to.

### 37.8 Privacy Audit

Before each release, a privacy audit verifies:
1. No new transmitted data fields without explicit documentation.
2. No new permissions without justification in the Permission Centre.
3. All logged data can be exported and deleted by the user.
4. Network capture confirms only documented TMP message types are transmitted.

---

