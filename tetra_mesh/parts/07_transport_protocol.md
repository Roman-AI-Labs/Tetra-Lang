## 10. Secure Transport Fabric

### 10.1 Architecture

```mermaid
graph TB
    subgraph "Transport Manager"
        TM[TransportManager]
        TS[TransportSelector]
        FH[FailoverHandler]
        HC[HealthChecker]
    end
    subgraph "Transports"
        USB_T[USB Transport]
        WIFI_T[Wi-Fi Transport]
        BT_T[Bluetooth Transport]
    end
    subgraph "Protocol"
        TMP[TMP Serialisation]
        TLS[TLS 1.3]
    end
    TM --> TS --> FH
    TM --> HC
    TS --> USB_T
    TS --> WIFI_T
    TS --> BT_T
    USB_T --> TMP
    WIFI_T --> TMP
    BT_T --> TMP
    TMP --> TLS
```

### 10.2 Transport Manager

The TransportManager is the single entry point for all inter-device communication. It abstracts transport selection, connection lifecycle, health monitoring, and failover.

```rust
struct TransportManager {
    transports: HashMap<TransportType, Box<dyn Transport>>,
    active_transport: Option<TransportType>,
    selector: TransportSelector,
    failover: FailoverHandler,
    health: HealthChecker,
    config: TransportConfig,
}

trait Transport: Send + Sync {
    fn connect(&mut self, target: &DeviceId) -> Result<Connection, TransportError>;
    fn disconnect(&mut self, connection: Connection) -> Result<(), TransportError>;
    fn send(&self, conn: &Connection, msg: TmpMessage) -> Result<(), TransportError>;
    fn receive(&self, conn: &Connection) -> Result<TmpMessage, TransportError>;
    fn is_healthy(&self, conn: &Connection) -> bool;
    fn latency_ms(&self, conn: &Connection) -> f64;
    fn throughput_bytes_s(&self, conn: &Connection) -> f64;
    fn transport_type(&self) -> TransportType;
}
```

### 10.3 Transport Selection

```rust
enum TransportType {
    UsbAdb,          // USB via ADB forward (tcp:PORT)
    UsbConsumer,     // USB direct (future: custom USB driver)
    WiFi,            // Wi-Fi direct or LAN
    Bluetooth,       // Bluetooth LE mesh networking
}

struct TransportSelector {
    preference_order: Vec<TransportType>,  // Configurable by user: [UsbAdb, WiFi, Bluetooth] or any combo
    fallback_enabled: bool,
    max_failover_attempts: u8,
    concurrent_transports: bool,          // Enable simultaneous use of multiple transports
}
```

Selection logic:
1. Users can configure which transports to enable via toggles (1, 2, or all 3).
2. When multiple transports are enabled, they operate concurrently for redundancy and load distribution.
3. Primary transport is selected from `preference_order`.
4. Secondary transports serve as backup or for parallel processing—jobs can be split across USB, Wi-Fi, and Bluetooth simultaneously.
5. All enabled transports may be connected simultaneously; the active transport is determined by health and performance metrics.
6. Toggle combination examples:
   - USB only: Lowest latency, cabled connection
   - Wi-Fi only: No cable needed, high throughput
   - Bluetooth only: Lowest power, ad-hoc mesh networking
   - USB + Wi-Fi: Cable primary with wireless fallback
   - USB + Wi-Fi + Bluetooth (all three): Maximum redundancy, full mesh cluster

### 10.4 Health Checking

```rust
struct HealthChecker {
    heartbeat_interval: Duration,   // Default: 5s
    heartbeat_timeout: Duration,    // Default: 15s (3 missed heartbeats)
    missed_heartbeats: HashMap<ConnectionId, u8>,
    max_missed: u8,                 // Default: 3
}
```

Heartbeat message: `TMP::HEARTBEAT { sequence: u64, timestamp: Timestamp }`.
Response: `TMP::HEARTBEAT_ACK { sequence: u64, timestamp: Timestamp }`.

When `max_missed` heartbeats go unacknowledged, the connection is marked unhealthy and failover is triggered.

### 10.5 Failover Behaviour

```mermaid
stateDiagram-v2
    [*] --> Active
    Active --> Degraded: health check fails
    Degraded --> Active: health restored
    Degraded --> Failover: max_missed reached
    Failover --> NewTransport: alternate available
    Failover --> Disconnected: no alternate
    NewTransport --> Active: health check passes
    Disconnected --> Active: manual reconnect
```

Failover preserves:
- **Job queue state** (jobs reassigned to new transport)
- **Session identity** (same DeviceId, same session key)
- **Phase context** (current phase ID unchanged; transport failure may trigger RECOVERY)

Failover does NOT preserve:
- In-flight messages (lost; must be retried at application layer)
- Partial transfer state (re-send from last acknowledged sequence number)

With multiple concurrent transports enabled:
- Failover only occurs when ALL enabled transports fail
- Jobs can be distributed across healthy transports simultaneously
- Load balancing can occur between transports based on performance metrics

### 10.6 TLS 1.3 Mutual Authentication

All transport channels (USB, Wi-Fi, and Bluetooth) use TLS 1.3 with mutual authentication via `rustls`.

```rust
struct TlsConfig {
    server_config: rustls::ServerConfig,
    client_config: rustls::ClientConfig,
    certificate_chain: Vec<Certificate>,
    private_key: PrivateKey,
    trusted_peers: Vec<Certificate>,    // Peer certs pinned at pairing
    require_mutual_auth: bool,           // Always true
    alpn_protocols: Vec<Vec<u8>>,       // ["tmp/1.0"]
}
```

Key properties:
- **Certificate pinning:** Peer certificates are exchanged and pinned during initial pairing. No CA infrastructure.
- **ALPN:** `tmp/1.0` protocol negotiation.
- **Cipher suites:** `TLS13_AES_256_GCM_SHA384` (required), `TLS13_CHACHA20_POLY1305_SHA256` (optional).
- **Session resumption:** Supported via TLS 1.3 session tickets (rotated every 60 minutes).

### 10.7 Connection Establishment

```mermaid
sequenceDiagram
    participant C as Client (Coordinator)
    participant S as Server (Worker)
    C->>S: TCP connect
    S->>C: ServerHello (TLS 1.3)
    C->>S: ClientHello + Certificate
    S->>C: CertificateRequest
    C->>S: Certificate + CertificateVerify
    S->>S: Verify client cert against pinned store
    S->>C: ServerFinished
    C->>C: Verify server cert against pinned store
    C->>S: ClientFinished
    C->>S: TMP::AUTHENTICATE { device_id, nonce }
    S->>C: TMP::AUTHENTICATE_ACK { device_id, signature }
    Note over C,S: Mutual authentication complete
```

### 10.8 Security Properties

| Property | Guarantee |
|----------|-----------|
| Confidentiality | AES-256-GCM; all payloads encrypted |
| Integrity | GCM authentication tag; MAC verification |
| Mutual authentication | Both peers present valid pinned certificates |
| Forward secrecy | ECDHE key exchange (X25519) |
| Replay protection | Sequence numbers + nonces in TMP layer |
| Certificate pinning | No external CA; peer certs exchanged out-of-band at pairing |

---

## 11. USB Communication

### 11.1 Transport Mechanism

USB communication uses **ADB forward** as the MVP transport. The Android device exposes a TCP port via `adb forward tcp:<local> tcp:<remote>`, and the desktop connects to `localhost:<local>`.

```
Desktop (x86_64)                     Android (ARM64)
│                                      │
│  TetraMesh Runtime                   │  TetraMesh Runtime (NDK)
│  → 127.0.0.1:<local_port> ──TCP──→  │  → localhost:<remote_port>
│                                      │
│  TLS 1.3 over TCP                   │
│  MessagePack-serialised TMP         │
```

### 11.2 ADB Forward Setup

```rust
struct UsbAdbTransport {
    local_port: u16,
    remote_port: u16,
    adb_path: PathBuf,              // Path to adb binary
    connection: Option<TlsConnection>,
}

impl UsbAdbTransport {
    fn setup(&mut self) -> Result<(), UsbError> {
        // 1. Execute: adb forward tcp:{local} tcp:{remote}
        // 2. Connect TLS to 127.0.0.1:{local}
        // 3. Perform mutual TLS handshake
        // 4. Return established connection
    }
}
```

### 11.3 USB Transport Properties

| Property | Value |
|----------|-------|
| Latency (RTT) | ~0.5-2ms (ADB forwarded TCP) |
| Throughput | Up to ~30 MB/s (USB 3.0 ADB) |
| Reliability | Connection-oriented (TCP) |
| Reconnection | Auto-detect cable removal; ADB re-forwards on reconnect |
| Power | Charging during operation (byproduct, not required) |

### 11.4 USB Disconnection Handling

When the USB cable is removed:
1. The TCP connection drops.
2. ADB forward is invalidated.
3. `TransportManager` detects health check failure (3 missed heartbeats).
4. `FailoverHandler` switches to Wi-Fi or Bluetooth if available.
5. Jobs in-flight are retried on the new transport.
6. When USB reconnects, `TransportSelector` may switch back (if `prefer_usb` is true).

### 11.5 Consumer USB (Future — M18+)

Direct USB communication without ADB dependency:
- Android: USB accessory mode or custom kernel module
- Desktop: libusb raw endpoint access
- Protocol: Same TMP over a custom USB bulk transfer protocol
- Benefit: No ADB dependency; works on unmodified consumer devices with USB accessory support
- Challenge: Android USB host/peripheral mode negotiation; USB driver maintenance across kernel versions

This is a stretch goal and NOT part of MVP.

---

## 12. Secure Wi-Fi

### 12.1 Transport Mechanism

Wi-Fi communication uses direct TCP connections with TLS 1.3 (mutual authentication). Both devices must be on the same local network, or one device must be reachable at a known IP.

```
Desktop (x86_64)                     Android (ARM64)
│                                      │
│  TetraMesh Runtime                   │  TetraMesh Runtime (NDK)
│  → <android_ip>:<port> ──TCP──→     │  → 0.0.0.0:<port>
│                                      │
│  TLS 1.3 over TCP                   │
│  MessagePack-serialised TMP         │
```

### 12.2 Wi-Fi Discovery

Devices discover each other via mDNS (multicast DNS):

```rust
struct WiFiDiscovery {
    service_type: String,           // "_tetramesh._tcp.local."
    service_name: String,           // "TetraMesh-<device_id_short>"
    mdns_responder: MdnsResponder,
    mdns_browser: MdnsBrowser,
}
```

Discovery flow:
1. Worker publishes `_tetramesh._tcp.local.` service on the local network.
2. Coordinator browses for `_tetramesh._tcp.local.` services.
3. Upon discovery, the coordinator resolves the worker's IP and port.
4. Coordinator initiates TLS connection to the resolved address.

### 12.3 Wi-Fi Transport Properties

| Property | Value |
|----------|-------|
| Latency (RTT) | ~1-5ms (local Wi-Fi); 10-50ms (routed) |
| Throughput | Up to ~100 MB/s (Wi-Fi 6 local) |
| Reliability | Connection-oriented (TCP) |
| Discovery | mDNS (zeroconf) |
| Security | TLS 1.3 mutual auth (same as USB) |

### 12.4 Wi-Fi Connection Management

```rust
struct WiFiTransport {
    bind_address: SocketAddr,           // 0.0.0.0:<port>
    mdns: WiFiDiscovery,
    listener: TcpListener,
    connections: HashMap<DeviceId, TlsConnection>,
    max_connections: usize,             // Default: 8
}
```

### 12.5 Wi-Fi Specific Security Considerations

- **Network isolation:** Wi-Fi operates only on the local network segment; no cloud relay.
- **Port selection:** Random high port (49152-65535) assigned at runtime.
- **mDNS scope:** Local-link only (TTL=1); not routable beyond the local network.
- **IP binding:** Worker binds to `0.0.0.0`; coordinator connects to the specific discovered IP.
- **No UPnP or NAT traversal:** Deliberate — keeps the system local-only. No port forwarding.

### 12.6 Wi-Fi Disconnection Handling

Same failover mechanism as USB (Section 11.4). If Wi-Fi is the only transport and it disconnects, the session enters RECOVERY phase. If Wi-Fi is a backup and USB/Bluetooth is healthy, the session continues on the primary transport.

---

## 13. Bluetooth Mesh Communication

### 13.1 Transport Mechanism

Bluetooth Low Energy (BLE) mesh networking enables secure communication between devices without requiring them to be on the same Wi-Fi network or physically connected via USB. This is particularly useful for ad-hoc networks, when Wi-Fi is unavailable, or for low-power background coordination. BLE mesh allows multiple devices to form a mesh cluster where messages can hop through intermediate nodes, extending range beyond direct BLE range.

```
Desktop (x86_64)                     Android (ARM64)
│                                      │
│  TetraMesh Runtime                   │  TetraMesh Runtime (NDK)
│  → BLE Mesh Network ──GATT──→       │  → BLE Mesh Network
│                                      │
│  TLS 1.3 over GATT                  │
│  MessagePack-serialised TMP         │
```

### 13.2 Bluetooth Mesh Discovery

Devices discover each other via BLE advertising and scanning. Each TetraMesh node advertises a specific GATT service UUID and can be discovered by nearby devices:

```rust
struct BluetoothDiscovery {
    service_uuid: String,           // "0000tetramesh-0000-1000-8000-00805f9b34fb"
    device_name_prefix: String,     // "TetraMesh-"
    ble_advertiser: BleAdvertiser,
    ble_scanner: BleScanner,
    mesh_network_id: Option<Uuid>,  // Assigned when joining the mesh cluster
}
```

Discovery flow:
1. Worker advertises BLE service with device identifier.
2. Coordinator scans for TetraMesh BLE services.
3. Upon discovery, the coordinator establishes GATT connection.
4. Coordinator initiates TLS connection over GATT characteristic.
5. Devices exchange mesh network credentials and join the cluster.

### 13.3 Bluetooth Mesh Cluster Formation

When multiple devices are connected via Bluetooth mesh:

```mermaid
graph TB
    C[Coordinator - Desktop]
    W1[Worker 1 - Android Phone]
    W2[Worker 2 - Android Tablet]
    W3[Worker 3 - Nearby Phone]
    
    C -->|"BLE (direct)"| W1
    C -->|"BLE (direct)"| W2
    W1 -->|"BLE (mesh relay)"| W3
    W2 -.->|"BLE (mesh relay)"| W3
    C -.->|"BLE (via W1/W2 mesh)"| W3
```

Key cluster properties:
- **Mesh topology:** Messages can route through intermediate nodes
- **Self-healing:** If one BLE link drops, messages find alternate paths
- **Range extension:** Each node acts as a relay, extending coverage beyond direct BLE range
- **Max cluster size:** 8 nodes per mesh cluster (MVP); scalable to 32+ with optimizations

### 13.4 Bluetooth Transport Properties

| Property | Value |
|----------|-------|
| Latency (RTT) | ~5-20ms (BLE GATT direct); 20-80ms (mesh relay) |
| Throughput | Up to ~1 MB/s (BLE 5.0 direct); ~200 KB/s (mesh relay) |
| Reliability | Connection-oriented (GATT) with mesh retransmission |
| Discovery | BLE advertising/scanning |
| Range | ~10-30 meters direct; extended via mesh hop relay |
| Power | Very low power consumption (BLE) |
| Max connections | 4 concurrent BLE connections per device |

### 13.5 Bluetooth Connection Management

```rust
struct BluetoothTransport {
    service_uuid: String,
    ble_discovery: BluetoothDiscovery,
    connections: HashMap<DeviceId, TlsConnection>,
    mesh_routing_table: HashMap<DeviceId, Vec<DeviceId>>,  // Mesh routing paths
    max_connections: usize,             // Default: 4 (BLE limitations)
    is_mesh_relay: bool,               // Whether this node relays messages
}
```

### 13.6 Bluetooth Security Considerations

- **Encryption:** All BLE communications are encrypted using SMP (Security Manager Protocol)
- **Pairing:** Devices pair using LE Secure Connections (P-256 elliptic curve cryptography)
- **Authorization:** Access control via GATT service permissions
- **Privacy:** MAC address randomization to prevent tracking
- **Mesh security:** Mesh messages are encrypted with network key and application key (dual-layer encryption)

### 13.7 Bluetooth Disconnection Handling

When Bluetooth connection is lost:
1. GATT connection drops.
2. `TransportManager` detects health check failure (3 missed heartbeats).
3. `FailoverHandler` switches to USB or Wi-Fi if available.
4. If mesh routing is active, messages re-route through alternate nodes.
5. Jobs in-flight are retried on the new transport.
6. When Bluetooth reconnects, it can resume as either primary or secondary transport.

### 13.8 Concurrent Transport Benefits

With multiple transports enabled simultaneously via user toggles:
- **Redundancy:** If one transport fails, others continue operation seamlessly
- **Load Balancing:** Distribute jobs across available transports based on performance
- **Performance Optimization:** Use fastest transport (USB) for critical jobs, Wi-Fi for bulk data, Bluetooth for coordination/telemetry
- **Power Management:** Use Bluetooth for low-power background tasks, USB/Wi-Fi for intensive workloads
- **Range Extension:** Bluetooth mesh extends reach beyond Wi-Fi range

### 13.9 Transport Toggle Configuration

Users can enable/disable each transport independently:

```
[Toggles in PhaseLink Dashboard]
┌─────────────────────────────────┐
│ Transport Toggles               │
├─────────────────────────────────┤
│ [✓] USB (ADB)    Latency: 1ms  │
│ [✓] Wi-Fi        Latency: 3ms  │
│ [✓] Bluetooth    Latency: 15ms │
├─────────────────────────────────┤
│ Status: All 3 transports active │
│ Mode: Full Mesh Cluster         │
└─────────────────────────────────┘
```

Any combination works:

| Combination | Use Case |
|------------|----------|
| USB only | Tethered compute, charging while working |
| Wi-Fi only | Wireless high-throughput |
| Bluetooth only | Ultra-portable, low-power mesh |
| USB + Wi-Fi | Cable primary, wireless backup |
| USB + Bluetooth | Cable data + wireless mesh control |
| Wi-Fi + Bluetooth | Wireless data + mesh extended range |
| All three | Maximum redundancy, full mesh cluster |

---

## 14. TetraMesh Protocol (TMP)

### 14.1 Protocol Overview

TMP is a binary, message-oriented protocol serialised with MessagePack. It operates over TLS 1.3 and defines the complete message vocabulary for device pairing, capability exchange, job management, mesh networking, and health monitoring.

### 14.2 Message Structure

```rust
#[derive(Serialize, Deserialize)]
struct TmpMessage {
    header: TmpHeader,
    body: TmpBody,
}

#[derive(Serialize, Deserialize)]
struct TmpHeader {
    version: u8,                    // Protocol version (1)
    message_id: Uuid,
    correlation_id: Option<Uuid>,   // For request-response correlation
    timestamp: Timestamp,
    sender_id: DeviceId,
    recipient_id: DeviceId,
    session_id: Uuid,
    phase_id: u32,
    sequence_number: u64,           // Monotonically increasing per session
    flags: TmpFlags,
    transport_type: TransportType,  // Indicates which transport was used
}

bitflags! {
    struct TmpFlags: u8 {
        const NONE            = 0x00;
        const COMPRESSED      = 0x01;   // Payload is zlib compressed
        const PRIORITY        = 0x02;   // High priority message
        const EXPECT_REPLY    = 0x04;   // Sender expects a response
        const IS_REPLY        = 0x08;   // This message is a response
        const IS_RETRY        = 0x10;   // Retransmission of a prior message
        const LAST_IN_BATCH   = 0x20;   // Final message in a batch
        const MULTICAST       = 0x40;   // Sent via mesh network to multiple recipients
    }
}
```

### 14.3 Message Types

```rust
#[derive(Serialize, Deserialize)]
enum TmpBody {
    // Connection lifecycle
    Hello { device_info: DeviceInfo },
    HelloAck { device_id: DeviceId, session_id: Uuid },
    Goodbye { reason: DisconnectReason },

    // Authentication
    Authenticate { device_id: DeviceId, nonce: [u8; 32] },
    AuthenticateAck { signature: Vec<u8> },

    // Capability exchange
    CapabilitiesRequest { nonce: [u8; 32] },
    CapabilitiesResponse { capabilities: DeviceCapabilities, signature: Vec<u8> },

    // Job management
    JobSubmit { job: JobPayload },
    JobAccept { job_id: Uuid, estimated_completion_ms: u64 },
    JobReject { job_id: Uuid, reason: RejectionReason },
    JobProgress { job_id: Uuid, progress_pct: f32 },
    JobResult { job_id: Uuid, result: JobResultPayload },
    JobCancel { job_id: Uuid, reason: String },

    // Health monitoring
    Heartbeat { sequence: u64, timestamp: Timestamp },
    HeartbeatAck { sequence: u64, timestamp: Timestamp },

    // Resource telemetry
    ResourceUpdate { metrics: ResourceMetrics },
    ResourceRequest {},
    ResourceResponse { metrics: ResourceMetrics },

    // Mesh network management
    MeshJoin { network_id: Uuid, node_id: DeviceId },
    MeshLeave { node_id: DeviceId, reason: String },
    MeshBroadcast { message: Vec<u8>, ttl: u8 },
    MeshRouteUpdate { routes: HashMap<DeviceId, Vec<DeviceId>> },

    // Error reporting
    Error { error_code: ErrorCode, message: String, details: Option<Vec<u8>> },
}
```

**Remote resource telemetry (Revision 2.22):** `ResourceMetrics` in
`ResourceRequest`/`ResourceResponse`/`ResourceUpdate` carries optional,
backward-compatible fields (all `#[serde(default)]`): aggregate
`cpu_usage_pct`, `per_core_cpu_usage_pct`, `memory_total_bytes`,
`memory_available_bytes`, `memory_usage_pct`, `network_rx_bytes_s`,
`network_tx_bytes_s`, `battery_pct`, `thermal_state`, `temperature_c`,
`active_jobs`, `completed_jobs`, `failed_jobs`, and `execution_time_ms`.
Missing fields decode as `None`/empty and are displayed as unknown; the
coordinator sanitises/clamps values before display (Section 29.6).

### 14.4 Message Flow Examples

**Job Submission:**
```
Coordinator → Worker:
  TMP::JOB_SUBMIT { job_id, operation, input_data, resource_budget }
  Flags: EXPECT_REPLY

Worker → Coordinator:
  TMP::JOB_ACCEPT { job_id, estimated_completion_ms }  [if accepted]
  OR
  TMP::JOB_REJECT { job_id, reason }                   [if rejected]
  Flags: IS_REPLY
```

**Mesh Broadcast:**
```
Coordinator → All Workers via Mesh:
  TMP::MESH_BROADCAST { message: <data>, ttl: 4 }
  Flags: MULTICAST

Each Worker → Coordinator:
  TMP::HEARTBEAT_ACK { sequence: broadcast_sequence }
```

### 14.5 Compression

Payload compression is optional and controlled by the `COMPRESSED` flag:
- When set, the MessagePack body is compressed with zlib (level 6) before TLS encryption.
- Compression is applied per-message; there is no session-level compression state.
- The scheduler decides whether to compress based on: `input_size > threshold` and `(compression_time + transmission_time) < uncompressed_transmission_time`.
- Default compression threshold: 4096 bytes.

### 14.6 Sequence Number Semantics

- Sequence numbers start at 0 for each new session.
- Each message increments the sender's sequence number by 1.
- The recipient tracks the last seen sequence number per sender.
- Gaps indicate message loss; the recipient sends `TMP::ERROR { error_code: SEQUENCE_GAP }`.
- The sender retransmits from the last acknowledged sequence.

### 14.7 Protocol Versioning

- Version field in header (currently `1`).
- Incompatible version → `TMP::ERROR { error_code: VERSION_MISMATCH, details: [supported_version] }`.
- New versions MUST be backward-compatible with Version 1 (additive changes only).

### 14.8 Wire Format

```
+----------------+------------------+
| 4 bytes         | N bytes           |
| MessagePack     | MessagePack       |
| length prefix   | TmpMessage        |
| (u32, big-end)  | (binary blobs as  |
|                 |  MessagePack bin) |
+----------------+------------------+
```

Length-prefixed framing enables streaming deserialisation. The length prefix is a 4-byte big-endian unsigned integer specifying the byte length of the following MessagePack payload.

### 14.9 Error Codes

| Code | Name | Description |
|------|------|-------------|
| 0x01 | VERSION_MISMATCH | Incompatible TMP version |
| 0x02 | AUTH_FAILED | Certificate validation failed |
| 0x03 | SEQUENCE_GAP | Missing sequence number |
| 0x04 | INVALID_MESSAGE | Malformed or schema-invalid message |
| 0x05 | OPERATION_UNKNOWN | Requested operation not in allowlist |
| 0x06 | RESOURCE_EXCEEDED | Job exceeds resource budget |
| 0x07 | WORKER_OVERLOADED | Worker cannot accept more jobs |
| 0x08 | TIMEOUT | Operation timed out |
| 0x09 | CHECKSUM_MISMATCH | Result integrity check failed |
| 0x0A | SESSION_EXPIRED | Session expired or invalidated |
| 0x0B | TRANSPORT_ERROR | Underlying transport failure |
| 0x0C | SHIZUKU_UNAVAILABLE | Shizuku service not available |
| 0x0D | PERMISSION_DENIED | Operation requires elevated permission |
| 0x0E | MESH_ERROR | Bluetooth mesh network error |
| 0x0F | TRANSPORT_UNAVAILABLE | Requested transport not available |

---
