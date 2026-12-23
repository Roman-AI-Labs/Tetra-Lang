//! Bluetooth Mesh transport implementation
//!
//! Implements Bluetooth Low Energy (BLE) mesh communication as described in
//! Section 13 of the TetraMesh Architecture document.
//!
//! Notes on scope: BLE GATT is a connection-oriented, packet-based transport.
//! This module presents the same `Transport` trait surface as USB and Wi-Fi and
//! runs TLS 1.3 over a byte-stream bridge derived from the GATT connection.
//! Mesh relay routing (Section 13.3) is modelled by the `mesh_routing_table`
//! and the `MeshRouteUpdate` TMP messages.

use crate::tmp::codec;
use crate::tmp::framing::{FrameReader, FrameWriter};
use crate::tmp::TmpMessage;
use crate::transport::{Connection, Transport, TransportError, TransportType};
use async_trait::async_trait;
use std::collections::HashMap;
use std::sync::Arc;
use tetramesh_core::DeviceId;
use tokio::io::{ReadHalf, WriteHalf};
use tokio::net::TcpStream;
use tokio::sync::Mutex;
use tokio_rustls::{TlsConnector, TlsStream};
use uuid::Uuid;

/// Well-known TetraMesh BLE service UUID (Section 13.2).
pub const TETRAMESH_SERVICE_UUID: &str = "0000tetramesh-0000-1000-8000-00805f9b34fb";

/// A single BLE connection: the TLS-over-GATT stream split into halves.
struct BluetoothConnection {
    reader: FrameReader<ReadHalf<TlsStream<TcpStream>>>,
    writer: FrameWriter<WriteHalf<TlsStream<TcpStream>>>,
}

/// BLE advertising/scanning discovery state (Section 13.2).
pub struct BluetoothDiscovery {
    pub service_uuid: String,
    pub device_name_prefix: String,
    pub mesh_network_id: Option<Uuid>,
}

impl Default for BluetoothDiscovery {
    fn default() -> Self {
        Self {
            service_uuid: TETRAMESH_SERVICE_UUID.to_string(),
            device_name_prefix: "TetraMesh-".to_string(),
            mesh_network_id: None,
        }
    }
}

/// A BLE device discovered by the scanner.
#[derive(Debug, Clone)]
pub struct DiscoveredBluetoothDevice {
    pub device_id: DeviceId,
    pub device_name: String,
    pub rssi_dbm: i16,
    /// Local TCP bridge port that the GATT byte-stream is exposed on.
    pub bridge_port: u16,
}

/// Bluetooth transport implementing the BLE mesh communication layer.
///
/// Mirrors the structure documented in Section 13.5.
pub struct BluetoothTransport {
    pub service_uuid: String,
    pub ble_discovery: BluetoothDiscovery,
    connections: Arc<Mutex<HashMap<String, BluetoothConnection>>>,
    /// Mesh routing paths: destination device -> ordered list of relay hops.
    pub mesh_routing_table: HashMap<DeviceId, Vec<DeviceId>>,
    /// Maximum concurrent BLE connections (BLE limitation, default 4).
    pub max_connections: usize,
    /// Whether this node relays messages for other nodes.
    pub is_mesh_relay: bool,
    tls_config: crate::tls::TlsConfig,
    bridge_address: std::net::SocketAddr,
}

impl BluetoothTransport {
    /// Create a new Bluetooth mesh transport.
    pub fn new(
        tls_config: crate::tls::TlsConfig,
        bridge_address: std::net::SocketAddr,
        max_connections: usize,
        is_mesh_relay: bool,
    ) -> Self {
        Self {
            service_uuid: TETRAMESH_SERVICE_UUID.to_string(),
            ble_discovery: BluetoothDiscovery::default(),
            connections: Arc::new(Mutex::new(HashMap::new())),
            mesh_routing_table: HashMap::new(),
            max_connections,
            is_mesh_relay,
            tls_config,
            bridge_address,
        }
    }

    /// Start advertising the TetraMesh BLE service (Section 13.2, step 1).
    ///
    /// A real implementation binds a GATT server and registers the advertised
    /// service UUID. Here we model the advertisement lifecycle.
    pub fn start_advertising(&mut self) -> Result<(), TransportError> {
        // Placeholder: real BLE stack (e.g. `bluer`, `btleplug`) advertises
        // `self.service_uuid` with a name prefixed by `device_name_prefix`.
        Ok(())
    }

    /// Scan for TetraMesh BLE devices (Section 13.2, step 2).
    pub async fn scan(&self) -> Result<Vec<DiscoveredBluetoothDevice>, TransportError> {
        // Placeholder: real scan would return discovered BLE peripherals.
        Ok(vec![])
    }

    /// Join a mesh cluster by adopting its network id (Section 13.2, step 5).
    pub fn join_mesh(&mut self, network_id: Uuid) {
        self.ble_discovery.mesh_network_id = Some(network_id);
    }

    /// Leave the current mesh cluster.
    pub fn leave_mesh(&mut self) {
        self.ble_discovery.mesh_network_id = None;
        self.mesh_routing_table.clear();
    }

    /// Update the mesh routing table (from a `MeshRouteUpdate` TMP message).
    pub fn update_routes(&mut self, routes: HashMap<DeviceId, Vec<DeviceId>>) {
        self.mesh_routing_table = routes;
    }

    /// Resolve the next hop toward a destination, if a mesh route exists.
    pub fn next_hop(&self, destination: &DeviceId) -> Option<&DeviceId> {
        next_hop_in(&self.mesh_routing_table, destination)
    }

    /// Number of active BLE connections.
    pub async fn active_connection_count(&self) -> usize {
        self.connections.lock().await.len()
    }
}

/// Pure routing lookup: the first relay hop toward `destination`, if any.
pub fn next_hop_in<'a>(
    table: &'a HashMap<DeviceId, Vec<DeviceId>>,
    destination: &DeviceId,
) -> Option<&'a DeviceId> {
    table.get(destination).and_then(|path| path.first())
}

#[async_trait]
impl Transport for BluetoothTransport {
    async fn connect(&mut self, target: &DeviceId) -> Result<Connection, TransportError> {
        // Enforce BLE concurrent-connection limit (Section 13.4).
        {
            let connections = self.connections.lock().await;
            if connections.len() >= self.max_connections {
                return Err(TransportError::NotAvailable(
                    "BLE maximum concurrent connections reached".to_string(),
                ));
            }
        }

        // Discover the target device via BLE scanning.
        let devices = self.scan().await?;
        let target_device = devices
            .into_iter()
            .find(|d| d.device_id == *target);

        // If not directly reachable, fall back to a mesh route if one exists.
        let bridge_port = match target_device {
            Some(dev) => dev.bridge_port,
            None => {
                if self.next_hop(target).is_some() {
                    // Routed via a relay node; the relay exposes the bridge.
                    self.bridge_address.port()
                } else {
                    return Err(TransportError::NotAvailable(
                        "Bluetooth device not found and no mesh route".to_string(),
                    ));
                }
            }
        };

        // Open the byte-stream bridge exposed by the GATT characteristic.
        let stream = TcpStream::connect(("127.0.0.1", bridge_port))
            .await
            .map_err(|e| {
                TransportError::ConnectionFailed(format!("BLE bridge connect failed: {}", e))
            })?;

        // Perform TLS 1.3 handshake over the GATT byte stream.
        let connector = TlsConnector::from(Arc::new(self.tls_config.client_config.clone()));
        let domain = rustls::ServerName::try_from("localhost")
            .map_err(|e| TransportError::ConnectionFailed(format!("Invalid domain: {}", e)))?;

        let tls_stream = connector
            .connect(domain, stream)
            .await
            .map_err(|e| TransportError::ConnectionFailed(format!("TLS handshake failed: {}", e)))?;

        let conn_id = format!("bt-{}-{}", target.0, bridge_port);
        let (rh, wh) = tokio::io::split(TlsStream::Client(tls_stream));
        let mut connections = self.connections.lock().await;
        connections.insert(
            conn_id.clone(),
            BluetoothConnection {
                reader: FrameReader::new(rh),
                writer: FrameWriter::new(wh),
            },
        );

        Ok(Connection {
            id: conn_id,
            transport_type: TransportType::Bluetooth,
            peer_id: target.clone(),
        })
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

    fn is_healthy(&self, _conn: &Connection) -> bool {
        // Health is tracked by TransportManager via missed heartbeats (Section 13.7).
        true
    }

    fn latency_ms(&self, _conn: &Connection) -> f64 {
        // Section 13.4: BLE GATT direct RTT ~5-20ms.
        15.0
    }

    fn throughput_bytes_s(&self, _conn: &Connection) -> f64 {
        // Section 13.4: BLE 5.0 direct up to ~1 MB/s.
        1_000_000.0
    }

    fn transport_type(&self) -> TransportType {
        TransportType::Bluetooth
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bluetooth_discovery_defaults() {
        let discovery = BluetoothDiscovery::default();
        assert_eq!(discovery.service_uuid, TETRAMESH_SERVICE_UUID);
        assert_eq!(discovery.device_name_prefix, "TetraMesh-");
        assert!(discovery.mesh_network_id.is_none());
    }

    #[test]
    fn test_next_hop_routing() {
        let dst = DeviceId("dst".to_string());
        let relay = DeviceId("relay".to_string());
        let mut routes: HashMap<DeviceId, Vec<DeviceId>> = HashMap::new();
        routes.insert(dst.clone(), vec![relay.clone()]);

        assert_eq!(next_hop_in(&routes, &dst), Some(&relay));
        assert_eq!(next_hop_in(&routes, &DeviceId("unknown".to_string())), None);
    }
}
