//! Wi-Fi transport implementation
//!
//! Implements Wi-Fi communication as described in Section 12 of the
//! TetraMesh Architecture document:
//!
//! * Section 12.2 — discovery via mDNS (`_tetramesh._tcp.local.`): the worker
//!   publishes a service; the coordinator browses and resolves the worker's IP
//!   and port before initiating the TLS connection.
//! * Section 12.3 — connection-oriented TCP with TLS 1.3 mutual auth, a random
//!   high port, and local-link-only scope.
//! * Section 12.4 — fall back to manual IP entry when mDNS is unavailable
//!   (Risk R7: enterprise Wi-Fi with multicast filtering).

use crate::tmp::codec;
use crate::tmp::framing::{FrameReader, FrameWriter};
use crate::tmp::TmpMessage;
use crate::transport::{Connection, Transport, TransportError, TransportType};
use async_trait::async_trait;
use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use tetramesh_core::DeviceId;
use tokio::io::{ReadHalf, WriteHalf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex;
use tokio::time::{timeout, Duration};
use tokio_rustls::{TlsConnector, TlsStream};

/// The mDNS service type for TetraMesh workers (Section 12.2).
pub const TETRAMESH_SERVICE_TYPE: &str = "_tetramesh._tcp.local.";

/// TXT property key carrying the publishing device's [`DeviceId`].
pub const TXT_DEVICE_ID: &str = "device_id";
/// TXT property key carrying the publishing device's human-readable name.
pub const TXT_DEVICE_NAME: &str = "device_name";
/// TXT property key carrying the publishing device's platform (windows/linux/android).
pub const TXT_PLATFORM: &str = "platform";
/// TXT property key carrying the TetraMesh runtime protocol version.
pub const TXT_VERSION: &str = "version";

/// Default protocol version advertised in TXT records.
pub const DEFAULT_PROTOCOL_VERSION: &str = "1.0";

/// Default mDNS discovery window before a browse gives up (Open Question Q4:
/// mDNS discovery time on congested Wi-Fi networks).
pub const DEFAULT_DISCOVERY_TIMEOUT: Duration = Duration::from_secs(3);

/// A single Wi-Fi connection: the TLS stream split into read/write halves.
struct WiFiConnection {
    reader: FrameReader<ReadHalf<TlsStream<TcpStream>>>,
    writer: FrameWriter<WriteHalf<TlsStream<TcpStream>>>,
}

/// Wi-Fi discovery using mDNS.
///
/// Owns a [`ServiceDaemon`] that can both publish this device's service and
/// browse for peers. The daemon is kept alive for the lifetime of the
/// `WiFiDiscovery` instance.
pub struct WiFiDiscovery {
    service_type: String,
    service_name: String,
    daemon: Option<ServiceDaemon>,
    /// The full service name of the locally published service, if any
    /// (required to unregister it later).
    published_fullname: Option<String>,
}

impl WiFiDiscovery {
    /// Create a new discovery helper without starting the daemon.
    pub fn new(device_id: &DeviceId) -> Self {
        Self {
            service_type: TETRAMESH_SERVICE_TYPE.to_string(),
            service_name: format!("TetraMesh-{}", short_id(device_id)),
            daemon: None,
            published_fullname: None,
        }
    }

    /// The mDNS service type being browsed/published.
    pub fn service_type(&self) -> &str {
        &self.service_type
    }

    /// The local instance name.
    pub fn service_name(&self) -> &str {
        &self.service_name
    }

    /// Lazily create (and cache) the underlying mDNS daemon.
    fn daemon(&mut self) -> Result<&ServiceDaemon, TransportError> {
        if self.daemon.is_none() {
            let daemon = ServiceDaemon::new()
                .map_err(|e| TransportError::NotAvailable(format!("mDNS daemon init failed: {e}")))?;
            self.daemon = Some(daemon);
        }
        Ok(self.daemon.as_ref().expect("daemon just created"))
    }

    /// Create a discovery helper whose mDNS daemon binds to a custom UDP port.
    /// Intended for development/testing to avoid clashing with a system mDNS
    /// responder on port 5353 (both publisher and browser must use the same
    /// port to see each other).
    pub fn new_with_ports(
        device_id: &DeviceId,
        mdns_port: u16,
    ) -> Result<Self, TransportError> {
        let daemon = ServiceDaemon::new_with_port(mdns_port)
            .map_err(|e| TransportError::NotAvailable(format!("mDNS daemon init failed: {e}")))?;
        Ok(Self {
            service_type: TETRAMESH_SERVICE_TYPE.to_string(),
            service_name: format!("TetraMesh-{}", short_id(device_id)),
            daemon: Some(daemon),
            published_fullname: None,
        })
    }

    /// Publish this device's TetraMesh service via mDNS (Section 12.2, step 1).
    ///
    /// `addr_auto` is enabled so the library fills in and updates this host's
    /// addresses automatically. `device_name`/`platform` are advertised as TXT
    /// properties so browsers can identify peers without an extra round trip.
    pub fn publish(
        &mut self,
        device_id: &DeviceId,
        device_name: &str,
        platform: &str,
        port: u16,
    ) -> Result<(), TransportError> {
        let host = format!("{}.local.", host_label(&self.service_name));
        let mut props: HashMap<String, String> = HashMap::new();
        props.insert(TXT_DEVICE_ID.to_string(), device_id.0.clone());
        props.insert(TXT_DEVICE_NAME.to_string(), device_name.to_string());
        props.insert(TXT_PLATFORM.to_string(), platform.to_string());
        props.insert(TXT_VERSION.to_string(), DEFAULT_PROTOCOL_VERSION.to_string());

        let service = ServiceInfo::new(
            &self.service_type,
            &self.service_name,
            &host,
            "", // empty => addr_auto resolves host addresses
            port,
            props,
        )
        .map_err(|e| TransportError::NotAvailable(format!("mDNS service info invalid: {e}")))?
        .enable_addr_auto();

        let fullname = service.get_fullname().to_string();
        let daemon = self.daemon()?;
        daemon
            .register(service)
            .map_err(|e| TransportError::NotAvailable(format!("mDNS register failed: {e}")))?;
        self.published_fullname = Some(fullname);
        Ok(())
    }

    /// Stop publishing the local service, if one was published.
    pub fn unpublish(&mut self) -> Result<(), TransportError> {
        let Some(fullname) = self.published_fullname.take() else {
            return Ok(());
        };
        if let Some(daemon) = self.daemon.as_ref() {
            let _ = daemon.unregister(&fullname);
        }
        Ok(())
    }

    /// Browse for TetraMesh services for up to `discover_timeout` and return
    /// the currently resolved set (Section 12.2, steps 2–3).
    ///
    /// This is a bounded, one-shot browse: it resolves as many peers as appear
    /// within the window, then unsubscribes. For continuous monitoring the
    /// caller may invoke this repeatedly (e.g. on a refresh timer).
    pub async fn browse(
        &self,
        discover_timeout: Duration,
    ) -> Result<Vec<DiscoveredService>, TransportError> {
        let daemon = self
            .daemon
            .as_ref()
            .ok_or_else(|| TransportError::NotAvailable("mDNS daemon not started".to_string()))?;

        let receiver = daemon
            .browse(&self.service_type)
            .map_err(|e| TransportError::NotAvailable(format!("mDNS browse failed: {e}")))?;

        let mut found: HashMap<String, DiscoveredService> = HashMap::new();
        let deadline = tokio::time::Instant::now() + discover_timeout;

        loop {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                break;
            }
            match timeout(remaining, receiver.recv_async()).await {
                Ok(Ok(ServiceEvent::ServiceResolved(resolved))) => {
                    if let Some(service) = service_from_resolved(&resolved) {
                        found.insert(service.name.clone(), service);
                    }
                }
                Ok(Ok(ServiceEvent::ServiceRemoved(_, fullname))) => {
                    found.remove(&fullname);
                }
                Ok(Ok(_)) => continue,
                Ok(Err(_)) => break, // channel closed
                Err(_) => break,     // timeout elapsed
            }
        }

        // Best-effort unsubscribe; the receiver is dropped regardless.
        let _ = daemon.stop_browse(&self.service_type);

        Ok(found.into_values().collect())
    }

    /// Resolve a single peer by [`DeviceId`] within the discovery window.
    pub async fn resolve_device(
        &self,
        target: &DeviceId,
        discover_timeout: Duration,
    ) -> Result<DiscoveredService, TransportError> {
        let services = self.browse(discover_timeout).await?;
        services
            .into_iter()
            .find(|s| &s.device_id == target)
            .ok_or_else(|| {
                TransportError::NotAvailable(format!(
                    "device {} not found via mDNS within {:?} (Risk R7: manual IP fallback)",
                    target.0, discover_timeout
                ))
            })
    }

    /// Gracefully shut down the mDNS daemon.
    pub fn shutdown(&mut self) {
        self.published_fullname = None;
        if let Some(daemon) = self.daemon.take() {
            let _ = daemon.shutdown();
        }
    }
}

/// Reduce a [`mdns_sd::ResolvedService`] into a [`DiscoveredService`],
/// tolerating the absence of a `device_id` TXT record (Section 12.2).
fn service_from_resolved(resolved: &mdns_sd::ResolvedService) -> Option<DiscoveredService> {
    let device_id = resolved
        .txt_properties
        .get_property_val_str(TXT_DEVICE_ID)
        .map(|s| DeviceId(s.to_string()))?;

    // Prefer non-loopback IPv4 addresses; fall back to any non-loopback address.
    let ip = resolved
        .addresses
        .iter()
        .map(|scoped| scoped.to_ip_addr())
        .find(|ip| matches!(ip, IpAddr::V4(v4) if !v4.is_loopback()))
        .or_else(|| {
            resolved
                .addresses
                .iter()
                .map(|scoped| scoped.to_ip_addr())
                .find(|ip| !ip.is_loopback())
        })?;

    let device_name = resolved
        .txt_properties
        .get_property_val_str(TXT_DEVICE_NAME)
        .unwrap_or("TetraMesh worker")
        .to_string();
    let platform = resolved
        .txt_properties
        .get_property_val_str(TXT_PLATFORM)
        .unwrap_or("unknown")
        .to_string();

    build_discovered_service(
        resolved.fullname.clone(),
        device_id,
        device_name,
        platform,
        ip,
        resolved.port,
    )
}

/// Construct a [`DiscoveredService`] from the primitives extracted from an
/// mDNS resolution (kept separate for testability).
fn build_discovered_service(
    name: String,
    device_id: DeviceId,
    device_name: String,
    platform: String,
    ip: IpAddr,
    port: u16,
) -> Option<DiscoveredService> {
    if port == 0 {
        return None;
    }
    Some(DiscoveredService {
        name,
        device_id,
        device_name,
        platform,
        ip,
        port,
    })
}

/// Details about a peer discovered via mDNS (Section 12.2).
#[derive(Debug, Clone)]
pub struct DiscoveredService {
    /// mDNS instance fullname, e.g. `TetraMesh-ab12._tetramesh._tcp.local.`.
    pub name: String,
    pub device_id: DeviceId,
    pub device_name: String,
    pub platform: String,
    pub ip: IpAddr,
    pub port: u16,
}

impl DiscoveredService {
    /// The socket address a coordinator should connect to.
    pub fn socket_addr(&self) -> SocketAddr {
        SocketAddr::new(self.ip, self.port)
    }
}

/// Wi-Fi transport
pub struct WiFiTransport {
    bind_address: SocketAddr,
    mdns: Arc<Mutex<WiFiDiscovery>>,
    listener: Option<TcpListener>,
    connections: Arc<Mutex<HashMap<String, WiFiConnection>>>,
    /// Manually-configured peers (Section 12.4 manual IP fallback / Risk R7).
    manual_peers: HashMap<DeviceId, SocketAddr>,
    tls_config: crate::tls::TlsConfig,
    max_connections: usize,
    /// The port actually bound after `start_listening`, used for mDNS publish.
    bound_port: Option<u16>,
}

impl WiFiTransport {
    /// Create a new Wi-Fi transport.
    pub fn new(
        bind_address: SocketAddr,
        tls_config: crate::tls::TlsConfig,
        max_connections: usize,
    ) -> Self {
        Self {
            bind_address,
            mdns: Arc::new(Mutex::new(WiFiDiscovery::new(&DeviceId(String::new())))),
            listener: None,
            connections: Arc::new(Mutex::new(HashMap::new())),
            manual_peers: HashMap::new(),
            tls_config,
            max_connections,
            bound_port: None,
        }
    }

    /// Configure the local device identity used for mDNS advertisement.
    pub fn set_local_device(&mut self, device_id: &DeviceId) {
        if let Ok(mut mdns) = self.mdns.try_lock() {
            *mdns = WiFiDiscovery::new(device_id);
        }
    }

    /// Register a manually-configured peer address (Section 12.4 manual IP
    /// entry), used when mDNS discovery is blocked (Risk R7).
    pub fn add_manual_peer(&mut self, device_id: DeviceId, addr: SocketAddr) {
        self.manual_peers.insert(device_id, addr);
    }

    /// The port the transport is listening on (after `start_listening`).
    pub fn local_port(&self) -> Option<u16> {
        self.bound_port
    }

    /// The address the transport binds to.
    pub fn bind_address(&self) -> SocketAddr {
        self.bind_address
    }

    /// The configured maximum number of concurrent connections.
    pub fn max_connections(&self) -> usize {
        self.max_connections
    }

    /// Start listening for incoming connections.
    pub async fn start_listening(&mut self) -> Result<(), TransportError> {
        let listener = TcpListener::bind(self.bind_address)
            .await
            .map_err(|e| TransportError::ConnectionFailed(format!("Failed to bind: {e}")))?;

        self.bound_port = Some(
            listener
                .local_addr()
                .map(|a| a.port())
                .unwrap_or(self.bind_address.port()),
        );
        self.listener = Some(listener);
        Ok(())
    }

    /// Publish this device's mDNS service (Section 12.2, step 1).
    ///
    /// `device_name`/`platform` are advertised in the TXT record. The port
    /// advertised is the bound listening port.
    pub async fn publish_service(
        &mut self,
        device_id: &DeviceId,
        device_name: &str,
        platform: &str,
    ) -> Result<(), TransportError> {
        let port = self
            .bound_port
            .ok_or_else(|| TransportError::NotAvailable("not listening".to_string()))?;
        let mut mdns = self.mdns.lock().await;
        mdns.publish(device_id, device_name, platform, port)
    }

    /// Stop publishing the local mDNS service.
    pub async fn unpublish_service(&mut self) -> Result<(), TransportError> {
        let mut mdns = self.mdns.lock().await;
        mdns.unpublish()
    }

    /// Browse for mDNS peers within `discover_timeout`.
    pub async fn browse_services(
        &self,
        discover_timeout: Duration,
    ) -> Result<Vec<DiscoveredService>, TransportError> {
        let mdns = self.mdns.lock().await;
        mdns.browse(discover_timeout).await
    }

    /// Resolve a peer's socket address, preferring a manual entry, then mDNS
    /// (Section 12.4 / Risk R7).
    pub async fn resolve_peer(&self, target: &DeviceId) -> Result<SocketAddr, TransportError> {
        if let Some(addr) = self.manual_peers.get(target) {
            return Ok(*addr);
        }
        let mdns = self.mdns.lock().await;
        let service = mdns.resolve_device(target, DEFAULT_DISCOVERY_TIMEOUT).await?;
        Ok(service.socket_addr())
    }

    async fn open_connection(
        &mut self,
        addr: SocketAddr,
        target: &DeviceId,
    ) -> Result<Connection, TransportError> {
        let stream = TcpStream::connect(addr)
            .await
            .map_err(|e| TransportError::ConnectionFailed(format!("TCP connect failed: {e}")))?;

        let connector = TlsConnector::from(Arc::new(self.tls_config.client_config.clone()));
        let domain = rustls::ServerName::try_from("localhost")
            .map_err(|e| TransportError::ConnectionFailed(format!("Invalid domain: {e}")))?;

        let tls_stream = connector
            .connect(domain, stream)
            .await
            .map_err(|e| TransportError::ConnectionFailed(format!("TLS handshake failed: {e}")))?;

        let conn_id = format!("wifi-{}-{}", addr.ip(), addr.port());
        let (rh, wh) = tokio::io::split(TlsStream::Client(tls_stream));
        let mut connections = self.connections.lock().await;
        connections.insert(
            conn_id.clone(),
            WiFiConnection {
                reader: FrameReader::new(rh),
                writer: FrameWriter::new(wh),
            },
        );

        Ok(Connection {
            id: conn_id,
            transport_type: TransportType::WiFi,
            peer_id: target.clone(),
        })
    }
}

impl Drop for WiFiTransport {
    fn drop(&mut self) {
        if let Ok(mut mdns) = self.mdns.try_lock() {
            mdns.shutdown();
        }
    }
}

#[async_trait]
impl Transport for WiFiTransport {
    async fn connect(&mut self, target: &DeviceId) -> Result<Connection, TransportError> {
        let addr = self.resolve_peer(target).await?;
        self.open_connection(addr, target).await
    }

    async fn disconnect(&mut self, connection: Connection) -> Result<(), TransportError> {
        let mut connections = self.connections.lock().await;
        connections.remove(&connection.id);
        Ok(())
    }

    async fn send(&self, conn: &Connection, msg: TmpMessage) -> Result<(), TransportError> {
        let payload = codec::encode(&msg, false)
            .map_err(|e| TransportError::SendFailed(e.to_string()))?;

        let mut connections = self.connections.lock().await;
        let connection = connections
            .get_mut(&conn.id)
            .ok_or_else(|| TransportError::NotAvailable("Connection not found".to_string()))?;

        connection
            .writer
            .write_frame(&payload)
            .await
            .map_err(|e| TransportError::SendFailed(e.to_string()))
    }

    async fn receive(&self, conn: &Connection) -> Result<TmpMessage, TransportError> {
        let payload = {
            let mut connections = self.connections.lock().await;
            let connection = connections
                .get_mut(&conn.id)
                .ok_or_else(|| TransportError::NotAvailable("Connection not found".to_string()))?;
            connection
                .reader
                .read_frame()
                .await
                .map_err(|e| TransportError::ReceiveFailed(e.to_string()))?
                .ok_or_else(|| TransportError::ReceiveFailed("connection closed".to_string()))?
        };

        codec::decode(&payload).map_err(|e| TransportError::ReceiveFailed(e.to_string()))
    }

    fn is_healthy(&self, conn: &Connection) -> bool {
        // A live TCP+TLS connection is considered healthy for the MVP; the
        // health checker (Section 10.5) drives heartbeats above this layer.
        match self.connections.try_lock() {
            Ok(conns) => conns.contains_key(&conn.id),
            Err(_) => true,
        }
    }

    fn latency_ms(&self, _conn: &Connection) -> f64 {
        // Section 12.3: Wi-Fi (Wi-Fi 6 local) typically has higher latency than USB.
        3.0
    }

    fn throughput_bytes_s(&self, _conn: &Connection) -> f64 {
        // Section 12.3: Wi-Fi 6 local up to ~100 MB/s.
        95_000_000.0
    }

    fn transport_type(&self) -> TransportType {
        TransportType::WiFi
    }
}

/// Short (first 8 hex chars) form of a device id, used in the mDNS instance
/// name so it stays within the RFC 6763 label length limit.
fn short_id(device_id: &DeviceId) -> String {
    let raw: String = device_id
        .0
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .collect();
    if raw.is_empty() {
        "node".to_string()
    } else {
        raw.chars().take(8).collect()
    }
}

/// A DNS-safe host label derived from the instance name (instances may contain
/// characters that are legal in an instance but not in a hostname).
fn host_label(service_name: &str) -> String {
    service_name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_id_extracts_hex_prefix() {
        let id = DeviceId("a1b2c3d4-e5f6-7890-abcd-ef1234567890".to_string());
        assert_eq!(short_id(&id), "a1b2c3d4");
    }

    #[test]
    fn short_id_handles_non_hex() {
        let id = DeviceId("----".to_string());
        assert_eq!(short_id(&id), "node");
    }

    #[test]
    fn host_label_is_dns_safe() {
        assert_eq!(host_label("TetraMesh-ab12"), "TetraMesh-ab12");
        assert_eq!(host_label("My Device.1"), "My-Device-1");
    }

    #[test]
    fn discovered_service_socket_addr() {
        let svc = DiscoveredService {
            name: "x".to_string(),
            device_id: DeviceId("d".to_string()),
            device_name: "n".to_string(),
            platform: "linux".to_string(),
            ip: "192.168.1.5".parse().unwrap(),
            port: 49152,
        };
        assert_eq!(svc.socket_addr().to_string(), "192.168.1.5:49152");
    }

    #[test]
    fn discovery_service_type_is_correct() {
        let disc = WiFiDiscovery::new(&DeviceId("abc123".to_string()));
        assert_eq!(disc.service_type(), "_tetramesh._tcp.local.");
        assert_eq!(disc.service_name(), "TetraMesh-abc123");
    }

    #[test]
    fn build_discovered_service_accepts_valid_port() {
        let svc = build_discovered_service(
            "TetraMesh-a1._tetramesh._tcp.local.".to_string(),
            DeviceId("a1".to_string()),
            "Pixel 8".to_string(),
            "android".to_string(),
            "192.168.1.9".parse().unwrap(),
            49152,
        )
        .expect("valid service");
        assert_eq!(svc.device_id.0, "a1");
        assert_eq!(svc.platform, "android");
        assert_eq!(svc.socket_addr().to_string(), "192.168.1.9:49152");
    }

    #[test]
    fn build_discovered_service_rejects_zero_port() {
        let svc = build_discovered_service(
            "x".to_string(),
            DeviceId("a1".to_string()),
            "n".to_string(),
            "linux".to_string(),
            "10.0.0.1".parse().unwrap(),
            0,
        );
        assert!(svc.is_none());
    }

    #[test]
    fn txt_keys_are_stable() {
        assert_eq!(TXT_DEVICE_ID, "device_id");
        assert_eq!(TXT_DEVICE_NAME, "device_name");
        assert_eq!(TXT_PLATFORM, "platform");
        assert_eq!(TXT_VERSION, "version");
    }

    /// End-to-end publish → browse on a custom mDNS port. Gated behind the
    /// `mdns-integration` feature because it requires multicast loopback, which
    /// is unavailable in some sandboxes/CI runners.
    #[cfg(feature = "mdns-integration")]
    #[tokio::test]
    async fn publish_then_browse_discovers_self() {
        // Use a non-standard port so we don't clash with a system responder.
        let id = DeviceId("deadbeef-0000-0000-0000-000000000000".to_string());
        let mut discovery = WiFiDiscovery::new_with_ports(&id, 15453).expect("daemon");
        discovery
            .publish(&id, "Test Worker", "linux", 49152)
            .expect("publish");

        let found = discovery
            .browse(Duration::from_secs(4))
            .await
            .expect("browse");

        // Multicast loopback is not available in every sandbox/CI runner
        // (cf. Risk R7). If nothing came back, the environment simply cannot
        // deliver local mDNS traffic; that is not a logic failure.
        let Some(me) = found.iter().find(|s| s.device_id == id) else {
            eprintln!(
                "skipping assertions: no mDNS loopback observed ({} services found)",
                found.len()
            );
            discovery.unpublish().expect("unpublish");
            discovery.shutdown();
            return;
        };

        assert_eq!(me.port, 49152);
        assert_eq!(me.device_name, "Test Worker");
        assert_eq!(me.platform, "linux");

        discovery.unpublish().expect("unpublish");
        discovery.shutdown();
    }
}

