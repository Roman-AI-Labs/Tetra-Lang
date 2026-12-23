//! Transport manager and base transport traits
//!
//! Implements the transport manager as described in Sections 10 and 32 of the
//! TetraMesh Architecture document: ordered transport selection, health
//! checking with missed-heartbeat accounting, bounded failover attempts and a
//! failover history for dashboard visibility (M14).

use crate::tmp::TmpMessage;
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use std::collections::HashMap;
use tetramesh_core::DeviceId;

// TransportType is the single source of truth from the core data models (Section 35).
pub use tetramesh_core::TransportType;

use thiserror::Error;

/// Maximum number of failover events retained in memory.
pub const MAX_FAILOVER_HISTORY: usize = 64;

/// Default heartbeat interval (Section 32.4: 5s).
pub const DEFAULT_HEARTBEAT_INTERVAL: std::time::Duration = std::time::Duration::from_secs(5);
/// Default connection timeout (Section 32.4: 15s).
pub const DEFAULT_HEARTBEAT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);
/// Default missed-heartbeat limit (Section 32.4: 3).
pub const DEFAULT_MAX_MISSED_HEARTBEATS: u8 = 3;

/// A transport selection / failover event (Section 32.2 failover history).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransportEvent {
    pub at: DateTime<Utc>,
    pub from: Option<TransportType>,
    pub to: TransportType,
    pub reason: String,
}

/// Transport manager
pub struct TransportManager {
    transports: HashMap<TransportType, Box<dyn Transport>>,
    active_transport: Option<TransportType>,
    selector: TransportSelector,
    failover: FailoverHandler,
    health: HealthChecker,
    config: TransportConfig,
}

/// Transport configuration (Section 32.3).
#[derive(Debug, Clone)]
pub struct TransportConfig {
    pub preference_order: Vec<TransportType>,
    pub fallback_enabled: bool,
    pub max_failover_attempts: u8,
}

impl Default for TransportConfig {
    fn default() -> Self {
        Self {
            preference_order: vec![TransportType::UsbAdb, TransportType::WiFi],
            fallback_enabled: true,
            max_failover_attempts: 3,
        }
    }
}

/// Transport selector
pub struct TransportSelector {
    preference_order: Vec<TransportType>,
    fallback_enabled: bool,
}

/// Failover handler
pub struct FailoverHandler {
    max_attempts: u8,
    attempts: u32,
    history: Vec<TransportEvent>,
}

/// Health checker
pub struct HealthChecker {
    heartbeat_interval: std::time::Duration,
    heartbeat_timeout: std::time::Duration,
    missed_heartbeats: HashMap<String, u8>,
    max_missed: u8,
}

/// Connection handle
#[derive(Debug, Clone)]
pub struct Connection {
    pub id: String,
    pub transport_type: TransportType,
    pub peer_id: DeviceId,
}

/// Transport error
#[derive(Debug, Error)]
pub enum TransportError {
    #[error("Connection failed: {0}")]
    ConnectionFailed(String),
    #[error("Send failed: {0}")]
    SendFailed(String),
    #[error("Receive failed: {0}")]
    ReceiveFailed(String),
    #[error("Transport not available: {0}")]
    NotAvailable(String),
    #[error("Authentication failed: {0}")]
    AuthenticationFailed(String),
    #[error("Protocol error: {0}")]
    ProtocolError(String),
}

/// Base transport trait
#[async_trait]
pub trait Transport: Send + Sync {
    /// Connect to a target device
    async fn connect(&mut self, target: &DeviceId) -> Result<Connection, TransportError>;
    
    /// Disconnect from a connection
    async fn disconnect(&mut self, connection: Connection) -> Result<(), TransportError>;
    
    /// Send a message
    async fn send(&self, conn: &Connection, msg: TmpMessage) -> Result<(), TransportError>;
    
    /// Receive a message
    async fn receive(&self, conn: &Connection) -> Result<TmpMessage, TransportError>;
    
    /// Check if connection is healthy
    fn is_healthy(&self, conn: &Connection) -> bool;
    
    /// Get connection latency in milliseconds
    fn latency_ms(&self, conn: &Connection) -> f64;
    
    /// Get connection throughput in bytes/second
    fn throughput_bytes_s(&self, conn: &Connection) -> f64;
    
    /// Get transport type
    fn transport_type(&self) -> TransportType;
}

/// Human-readable transport label for events/policy strings.
pub fn transport_label(t: &TransportType) -> &'static str {
    match t {
        TransportType::UsbAdb => "usb",
        TransportType::UsbConsumer => "usb-consumer",
        TransportType::WiFi => "wifi",
        TransportType::Bluetooth => "bluetooth",
    }
}

impl TransportManager {
    /// Create a new transport manager
    pub fn new(config: TransportConfig) -> Self {
        Self {
            transports: HashMap::new(),
            active_transport: None,
            selector: TransportSelector {
                preference_order: config.preference_order.clone(),
                fallback_enabled: config.fallback_enabled,
            },
            failover: FailoverHandler {
                max_attempts: config.max_failover_attempts,
                attempts: 0,
                history: Vec::new(),
            },
            health: HealthChecker {
                heartbeat_interval: DEFAULT_HEARTBEAT_INTERVAL,
                heartbeat_timeout: DEFAULT_HEARTBEAT_TIMEOUT,
                missed_heartbeats: HashMap::new(),
                max_missed: DEFAULT_MAX_MISSED_HEARTBEATS,
            },
            config,
        }
    }

    /// Access the configuration.
    pub fn config(&self) -> &TransportConfig {
        &self.config
    }

    /// The active transport, if a connection has been established.
    pub fn active_transport(&self) -> Option<&TransportType> {
        self.active_transport.as_ref()
    }

    /// Ordered failover/connection event history (oldest first).
    pub fn failover_history(&self) -> &[TransportEvent] {
        &self.failover.history
    }

    /// Remaining failover attempts before the configured cap is reached.
    pub fn remaining_failover_attempts(&self) -> u8 {
        self.failover
            .max_attempts
            .saturating_sub(self.failover.attempts.min(u8::MAX as u32) as u8)
    }

    /// Number of transports registered.
    pub fn transport_count(&self) -> usize {
        self.transports.len()
    }

    /// Configured heartbeat interval (Section 32.4).
    pub fn heartbeat_interval(&self) -> std::time::Duration {
        self.health.heartbeat_interval
    }

    /// Configured heartbeat timeout (Section 32.4).
    pub fn heartbeat_timeout(&self) -> std::time::Duration {
        self.health.heartbeat_timeout
    }

    /// Missed-heartbeat count recorded for a peer.
    pub fn missed_heartbeats(&self, peer: &DeviceId) -> u8 {
        self.health
            .missed_heartbeats
            .get(&peer.0)
            .copied()
            .unwrap_or(0)
    }

    fn push_event(&mut self, from: Option<TransportType>, to: TransportType, reason: String) {
        self.failover.history.push(TransportEvent {
            at: Utc::now(),
            from,
            to,
            reason,
        });
        if self.failover.history.len() > MAX_FAILOVER_HISTORY {
            let drain = self.failover.history.len() - MAX_FAILOVER_HISTORY;
            self.failover.history.drain(0..drain);
        }
    }
    
    /// Add a transport implementation
    pub fn add_transport(&mut self, transport_type: TransportType, transport: Box<dyn Transport>) {
        self.transports.insert(transport_type, transport);
    }
    
    /// Connect to a device, trying transports in preference order (Section 10.3).
    pub async fn connect(&mut self, target: &DeviceId) -> Result<Connection, TransportError> {
        let order = self.selector.preference_order.clone();
        let mut failed: Vec<TransportType> = Vec::new();
        let mut last_error: Option<TransportError> = None;
        for transport_type in order {
            let attempt = match self.transports.get_mut(&transport_type) {
                Some(transport) => Some(transport.connect(target).await),
                None => None,
            };
            match attempt {
                Some(Ok(connection)) => {
                    self.active_transport = Some(transport_type.clone());
                    self.failover.attempts = 0;
                    let (from, reason) = match failed.last() {
                        Some(prev) => (
                            Some(prev.clone()),
                            format!("{} unavailable", transport_label(prev)),
                        ),
                        None => (None, "initial connection".to_string()),
                    };
                    self.push_event(from, transport_type, reason);
                    return Ok(connection);
                }
                Some(Err(err)) => {
                    last_error = Some(err);
                    failed.push(transport_type);
                }
                None => {}
            }
        }
        Err(last_error.unwrap_or_else(|| {
            TransportError::NotAvailable("No available transport".to_string())
        }))
    }

    /// Fail over from a failed connection to the next available transport
    /// (Section 10.5 / Section 32.3). Bounded by `max_failover_attempts`.
    pub async fn failover(
        &mut self,
        failed_conn: &Connection,
        target: &DeviceId,
    ) -> Result<Connection, TransportError> {
        if !self.selector.fallback_enabled {
            return Err(TransportError::NotAvailable(
                "automatic failover disabled".to_string(),
            ));
        }
        if self.failover.attempts >= self.failover.max_attempts as u32 {
            return Err(TransportError::NotAvailable(
                "maximum failover attempts reached".to_string(),
            ));
        }
        self.failover.attempts += 1;
        let order = self.selector.preference_order.clone();
        let mut last_error: Option<TransportError> = None;
        for transport_type in order {
            if transport_type == failed_conn.transport_type {
                continue;
            }
            let attempt = match self.transports.get_mut(&transport_type) {
                Some(transport) => Some(transport.connect(target).await),
                None => None,
            };
            match attempt {
                Some(Ok(connection)) => {
                    self.active_transport = Some(transport_type.clone());
                    let reason = format!(
                        "failover from {}",
                        transport_label(&failed_conn.transport_type)
                    );
                    self.push_event(Some(failed_conn.transport_type.clone()), transport_type, reason);
                    return Ok(connection);
                }
                Some(Err(err)) => last_error = Some(err),
                None => {}
            }
        }
        Err(last_error.unwrap_or_else(|| {
            TransportError::NotAvailable("no alternate transport available".to_string())
        }))
    }

    /// Check whether the connection's transport reports it healthy.
    pub fn is_healthy(&self, conn: &Connection) -> bool {
        self.transports
            .get(&conn.transport_type)
            .map(|transport| transport.is_healthy(conn))
            .unwrap_or(false)
    }

    /// Check transport health and update missed-heartbeat accounting.
    /// Returns `true` when the transport reports healthy (which resets the
    /// missed counter); on an unhealthy result the missed count increments.
    pub fn check_health(&mut self, conn: &Connection) -> bool {
        let healthy = self.is_healthy(conn);
        if healthy {
            self.health.missed_heartbeats.remove(&conn.peer_id.0);
        } else {
            let count = self
                .health
                .missed_heartbeats
                .entry(conn.peer_id.0.clone())
                .or_insert(0);
            *count = count.saturating_add(1);
        }
        healthy
    }

    /// Record a successful heartbeat for a peer, resetting its missed count.
    pub fn record_heartbeat(&mut self, peer: &DeviceId) {
        self.health.missed_heartbeats.remove(&peer.0);
    }

    /// Record a missed heartbeat for a peer. Returns `true` once the configured
    /// missed-heartbeat limit is reached (connection considered failed).
    pub fn record_missed_heartbeat(&mut self, peer: &DeviceId) -> bool {
        let count = self
            .health
            .missed_heartbeats
            .entry(peer.0.clone())
            .or_insert(0);
        *count = count.saturating_add(1);
        *count >= self.health.max_missed
    }
    
    /// Send a message
    pub async fn send(&self, conn: &Connection, msg: TmpMessage) -> Result<(), TransportError> {
        if let Some(transport) = self.transports.get(&conn.transport_type) {
            transport.send(conn, msg).await
        } else {
            Err(TransportError::NotAvailable("Transport not found".to_string()))
        }
    }
    
    /// Receive a message
    pub async fn receive(&self, conn: &Connection) -> Result<TmpMessage, TransportError> {
        if let Some(transport) = self.transports.get(&conn.transport_type) {
            transport.receive(conn).await
        } else {
            Err(TransportError::NotAvailable("Transport not found".to_string()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    struct MockTransport {
        kind: TransportType,
        fail_connect: Arc<AtomicBool>,
        healthy: Arc<AtomicBool>,
    }

    impl MockTransport {
        fn new(kind: TransportType) -> Self {
            Self {
                kind,
                fail_connect: Arc::new(AtomicBool::new(false)),
                healthy: Arc::new(AtomicBool::new(true)),
            }
        }
    }

    #[async_trait]
    impl Transport for MockTransport {
        async fn connect(&mut self, target: &DeviceId) -> Result<Connection, TransportError> {
            if self.fail_connect.load(Ordering::SeqCst) {
                return Err(TransportError::ConnectionFailed("mock failure".into()));
            }
            Ok(Connection {
                id: format!("{:?}-{}", self.kind, target.0),
                transport_type: self.kind.clone(),
                peer_id: target.clone(),
            })
        }
        async fn disconnect(&mut self, _connection: Connection) -> Result<(), TransportError> {
            Ok(())
        }
        async fn send(&self, _conn: &Connection, _msg: TmpMessage) -> Result<(), TransportError> {
            Ok(())
        }
        async fn receive(&self, _conn: &Connection) -> Result<TmpMessage, TransportError> {
            Err(TransportError::NotAvailable("mock".into()))
        }
        fn is_healthy(&self, _conn: &Connection) -> bool {
            self.healthy.load(Ordering::SeqCst)
        }
        fn latency_ms(&self, _conn: &Connection) -> f64 {
            1.0
        }
        fn throughput_bytes_s(&self, _conn: &Connection) -> f64 {
            1_000.0
        }
        fn transport_type(&self) -> TransportType {
            self.kind.clone()
        }
    }

    fn target() -> DeviceId {
        DeviceId("peer-1".into())
    }

    #[tokio::test]
    async fn test_connect_prefers_order_and_falls_back() {
        let usb = MockTransport::new(TransportType::UsbAdb);
        usb.fail_connect.store(true, Ordering::SeqCst);
        let mut manager = TransportManager::new(TransportConfig::default());
        manager.add_transport(TransportType::UsbAdb, Box::new(usb));
        manager.add_transport(TransportType::WiFi, Box::new(MockTransport::new(TransportType::WiFi)));

        let conn = manager.connect(&target()).await.unwrap();
        assert_eq!(conn.transport_type, TransportType::WiFi);
        assert_eq!(manager.active_transport(), Some(&TransportType::WiFi));
        let history = manager.failover_history();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].from, Some(TransportType::UsbAdb));
        assert_eq!(history[0].to, TransportType::WiFi);
        assert_eq!(history[0].reason, "usb unavailable");
    }

    #[tokio::test]
    async fn test_connect_returns_error_when_all_fail() {
        let usb = MockTransport::new(TransportType::UsbAdb);
        usb.fail_connect.store(true, Ordering::SeqCst);
        let wifi = MockTransport::new(TransportType::WiFi);
        wifi.fail_connect.store(true, Ordering::SeqCst);
        let mut manager = TransportManager::new(TransportConfig::default());
        manager.add_transport(TransportType::UsbAdb, Box::new(usb));
        manager.add_transport(TransportType::WiFi, Box::new(wifi));
        assert!(manager.connect(&target()).await.is_err());
        assert!(manager.active_transport().is_none());
        assert!(manager.failover_history().is_empty());
    }

    #[tokio::test]
    async fn test_failover_bounded_and_recorded() {
        let config = TransportConfig {
            max_failover_attempts: 1,
            ..TransportConfig::default()
        };
        let mut manager = TransportManager::new(config);
        manager.add_transport(TransportType::UsbAdb, Box::new(MockTransport::new(TransportType::UsbAdb)));
        manager.add_transport(TransportType::WiFi, Box::new(MockTransport::new(TransportType::WiFi)));

        let failed = Connection {
            id: "wifi-1".into(),
            transport_type: TransportType::WiFi,
            peer_id: target(),
        };
        let new_conn = manager.failover(&failed, &target()).await.unwrap();
        assert_eq!(new_conn.transport_type, TransportType::UsbAdb);
        assert_eq!(manager.active_transport(), Some(&TransportType::UsbAdb));
        assert_eq!(manager.remaining_failover_attempts(), 0);
        let history = manager.failover_history();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].from, Some(TransportType::WiFi));
        assert_eq!(history[0].to, TransportType::UsbAdb);
        assert!(history[0].reason.contains("failover"));

        // Cap reached: second failover must be rejected.
        assert!(manager.failover(&failed, &target()).await.is_err());
    }

    #[tokio::test]
    async fn test_failover_disabled() {
        let config = TransportConfig {
            fallback_enabled: false,
            ..TransportConfig::default()
        };
        let mut manager = TransportManager::new(config);
        manager.add_transport(TransportType::WiFi, Box::new(MockTransport::new(TransportType::WiFi)));
        let failed = Connection {
            id: "usb-1".into(),
            transport_type: TransportType::UsbAdb,
            peer_id: target(),
        };
        assert!(manager.failover(&failed, &target()).await.is_err());
    }

    #[tokio::test]
    async fn test_health_check_and_missed_heartbeats() {
        let healthy = Arc::new(AtomicBool::new(true));
        let mut transport = MockTransport::new(TransportType::WiFi);
        transport.healthy = healthy.clone();
        let mut manager = TransportManager::new(TransportConfig::default());
        manager.add_transport(TransportType::WiFi, Box::new(transport));
        let conn = Connection {
            id: "wifi-1".into(),
            transport_type: TransportType::WiFi,
            peer_id: target(),
        };
        assert!(manager.check_health(&conn));
        assert_eq!(manager.missed_heartbeats(&target()), 0);

        healthy.store(false, Ordering::SeqCst);
        assert!(!manager.check_health(&conn));
        assert_eq!(manager.missed_heartbeats(&target()), 1);
        assert!(!manager.record_missed_heartbeat(&target())); // 2
        assert!(manager.record_missed_heartbeat(&target())); // 3 = threshold
        manager.record_heartbeat(&target());
        assert_eq!(manager.missed_heartbeats(&target()), 0);
    }
}
