//! USB transport implementation
//!
//! Implements USB communication using ADB forward as described in Section 11
//! of the TetraMesh Architecture document.

use crate::tmp::codec;
use crate::tmp::framing::{FrameReader, FrameWriter};
use crate::tmp::TmpMessage;
use crate::transport::{Connection, Transport, TransportError, TransportType};
use async_trait::async_trait;
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use tetramesh_core::DeviceId;
use tokio::io::{ReadHalf, WriteHalf};
use tokio::net::TcpStream;
use tokio::sync::Mutex;
use tokio_rustls::{TlsConnector, TlsStream};

/// A single USB ADB connection: the TLS stream split into read/write halves so
/// that `send` and `receive` (both `&self`) can operate independently.
struct UsbConnection {
    reader: FrameReader<ReadHalf<TlsStream<TcpStream>>>,
    writer: FrameWriter<WriteHalf<TlsStream<TcpStream>>>,
}

/// USB ADB transport
pub struct UsbAdbTransport {
    local_port: u16,
    remote_port: u16,
    adb_path: PathBuf,
    device_serial: Option<String>,
    tls_config: crate::tls::TlsConfig,
    connections: Arc<Mutex<HashMap<String, UsbConnection>>>,
}

impl UsbAdbTransport {
    /// Create a new USB ADB transport
    pub fn new(
        local_port: u16,
        remote_port: u16,
        adb_path: PathBuf,
        tls_config: crate::tls::TlsConfig,
    ) -> Self {
        Self {
            local_port,
            remote_port,
            adb_path,
            device_serial: None,
            tls_config,
            connections: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Configure the ADB device serial used for `adb -s <serial> forward`
    /// (Section 11.2). When unset, `adb` selects the sole connected device.
    pub fn set_device_serial(&mut self, serial: impl Into<String>) {
        self.device_serial = Some(serial.into());
    }
    
    /// Setup ADB forward
    fn setup_adb_forward(&self, device_serial: Option<&str>) -> Result<(), TransportError> {
        let mut command = Command::new(&self.adb_path);
        if let Some(serial) = device_serial {
            command.args(["-s", serial]);
        }
        let output = command
            .args([
                "forward",
                &format!("tcp:{}", self.local_port),
                &format!("tcp:{}", self.remote_port),
            ])
            .output()
            .map_err(|e| TransportError::ConnectionFailed(format!("ADB command failed: {}", e)))?;
            
        if !output.status.success() {
            return Err(TransportError::ConnectionFailed(format!(
                "ADB forward failed: {}",
                String::from_utf8_lossy(&output.stderr)
            )));
        }
        
        Ok(())
    }
    
    /// Teardown ADB forward
    fn teardown_adb_forward(&self, device_serial: &str) -> Result<(), TransportError> {
        let output = Command::new(&self.adb_path)
            .args([
                "-s",
                device_serial,
                "forward",
                "--remove",
                &format!("tcp:{}", self.local_port),
            ])
            .output()
            .map_err(|e| TransportError::ConnectionFailed(format!("ADB command failed: {}", e)))?;
            
        if !output.status.success() {
            return Err(TransportError::ConnectionFailed(format!(
                "ADB forward removal failed: {}",
                String::from_utf8_lossy(&output.stderr)
            )));
        }
        
        Ok(())
    }
}

#[async_trait]
impl Transport for UsbAdbTransport {
    async fn connect(&mut self, target: &DeviceId) -> Result<Connection, TransportError> {
        // Use the configured ADB serial when provided; otherwise let adb pick
        // the sole connected device. The device id remains the peer identity.
        let device_serial = self.device_serial.clone();

        // Setup ADB forward
        self.setup_adb_forward(device_serial.as_deref())?;
        
        // Connect via TLS over TCP
        let stream = TcpStream::connect(("127.0.0.1", self.local_port))
            .await
            .map_err(|e| TransportError::ConnectionFailed(format!("TCP connect failed: {}", e)))?;
            
        // Perform TLS handshake
        let connector = TlsConnector::from(Arc::new(self.tls_config.client_config.clone()));
        let domain = rustls::ServerName::try_from("localhost")
            .map_err(|e| TransportError::ConnectionFailed(format!("Invalid domain: {}", e)))?;
            
        let tls_stream = connector.connect(domain, stream).await
            .map_err(|e| TransportError::ConnectionFailed(format!("TLS handshake failed: {}", e)))?;
            
        let conn_id = format!(
            "usb-{}-{}",
            device_serial.as_deref().unwrap_or("default"),
            self.local_port
        );
        let (rh, wh) = tokio::io::split(TlsStream::Client(tls_stream));
        let mut connections = self.connections.lock().await;
        connections.insert(
            conn_id.clone(),
            UsbConnection {
                reader: FrameReader::new(rh),
                writer: FrameWriter::new(wh),
            },
        );

        Ok(Connection {
            id: conn_id,
            transport_type: TransportType::UsbAdb,
            peer_id: target.clone(),
        })
    }
    
    async fn disconnect(&mut self, connection: Connection) -> Result<(), TransportError> {
        // Drop the connection.
        {
            let mut connections = self.connections.lock().await;
            connections.remove(&connection.id);
        }
        // Teardown ADB forward.
        if let Some(pos) = connection.id.find('-') {
            let device_serial = &connection.id[pos + 1..];
            if let Some(port_pos) = device_serial.find('-') {
                let serial = &device_serial[..port_pos];
                self.teardown_adb_forward(serial)?;
            }
        }
        
        Ok(())
    }
    
    async fn send(&self, conn: &Connection, msg: TmpMessage) -> Result<(), TransportError> {
        // Serialise with the TMP codec, then frame and write over TLS.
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
        // Read a frame over TLS, then decode with the TMP codec.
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
        match self.connections.try_lock() {
            Ok(conns) => conns.contains_key(&conn.id),
            Err(_) => true,
        }
    }
    
    fn latency_ms(&self, _conn: &Connection) -> f64 {
        1.0 // Placeholder - USB ADB typically has very low latency
    }
    
    fn throughput_bytes_s(&self, _conn: &Connection) -> f64 {
        30_000_000.0 // Placeholder - USB 3.0 ADB can achieve ~30 MB/s
    }
    
    fn transport_type(&self) -> TransportType {
        TransportType::UsbAdb
    }
}