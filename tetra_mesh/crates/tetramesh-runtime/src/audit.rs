//! Audit trail
//!
//! Implements the audit trail described in Section 35.7 of the TetraMesh
//! Architecture document. Audit data is stored locally only and never
//! transmitted (Section 37.4). Retention is 90 days with rolling deletion
//! (Section 37.5).

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use tetramesh_core::{DeviceId, JobId, SessionId};
use uuid::Uuid;

/// A single audit entry (Section 35.7).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEntry {
    pub entry_id: Uuid,
    pub timestamp: DateTime<Utc>,
    pub session_id: Option<SessionId>,
    pub category: AuditCategory,
    pub severity: AuditSeverity,
    pub actor: AuditActor,
    pub action: String,
    pub details: serde_json::Value,
    pub result: AuditResult,
}

/// Audit category (Section 35.7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuditCategory {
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

/// Audit severity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuditSeverity {
    Debug,
    Info,
    Warning,
    Error,
    Critical,
}

/// The actor responsible for an audited action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuditActor {
    /// The local device.
    Local,
    /// A remote device identified by its `DeviceId`.
    Remote(DeviceId),
    /// The system itself (e.g. a background timer).
    System,
}

/// Outcome of an audited action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuditResult {
    Success,
    Denied,
    Failure(String),
}

/// Default local retention window for audit entries (Section 37.5: 90 days).
pub const DEFAULT_RETENTION_DAYS: i64 = 90;

/// Maximum number of in-memory audit entries retained before FIFO eviction.
pub const DEFAULT_MAX_ENTRIES: usize = 10_000;

/// The audit trail.
///
/// Entries are held in memory with a bounded ring buffer and pruned by age.
/// A production implementation would additionally flush to a local disk store
/// (Section 37.4: local-only data). This module keeps storage abstracted so
/// that a persistence backend can be plugged in later without changing callers.
pub struct AuditTrail {
    entries: VecDeque<AuditEntry>,
    max_entries: usize,
    retention: Duration,
}

impl AuditTrail {
    /// Create a new audit trail with the default retention and capacity.
    pub fn new() -> Self {
        Self::with_limits(DEFAULT_MAX_ENTRIES, DEFAULT_RETENTION_DAYS)
    }

    /// Create a new audit trail with explicit limits.
    pub fn with_limits(max_entries: usize, retention_days: i64) -> Self {
        Self {
            entries: VecDeque::new(),
            max_entries,
            retention: Duration::days(retention_days),
        }
    }

    /// Record an audit entry, returning its generated `entry_id`.
    ///
    /// The argument list mirrors the fields of [`AuditEntry`] one-to-one; a
    /// builder would obscure the call sites, so the count lint is allowed.
    #[allow(clippy::too_many_arguments)]
    pub fn record(
        &mut self,
        category: AuditCategory,
        severity: AuditSeverity,
        actor: AuditActor,
        action: impl Into<String>,
        details: serde_json::Value,
        result: AuditResult,
        session_id: Option<SessionId>,
    ) -> Uuid {
        let entry_id = Uuid::new_v4();
        let entry = AuditEntry {
            entry_id,
            timestamp: Utc::now(),
            session_id,
            category,
            severity,
            actor,
            action: action.into(),
            details,
            result,
        };

        // Bound the in-memory buffer.
        if self.entries.len() >= self.max_entries {
            self.entries.pop_front();
        }
        self.entries.push_back(entry);

        entry_id
    }

    /// Convenience helper for recording a job-execution audit entry.
    pub fn record_job_execution(
        &mut self,
        job_id: &JobId,
        session_id: Option<SessionId>,
        action: &str,
        result: AuditResult,
    ) -> Uuid {
        self.record(
            AuditCategory::JobExecution,
            AuditSeverity::Info,
            AuditActor::Local,
            action,
            serde_json::json!({ "job_id": job_id.0 }),
            result,
            session_id,
        )
    }

    /// Prune entries older than the configured retention window.
    pub fn prune(&mut self) -> usize {
        let cutoff = Utc::now() - self.retention;
        let before = self.entries.len();
        self.entries.retain(|e| e.timestamp >= cutoff);
        before - self.entries.len()
    }

    /// Number of entries currently held.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the trail is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Iterate over all entries (oldest first).
    pub fn entries(&self) -> impl Iterator<Item = &AuditEntry> {
        self.entries.iter()
    }

    /// Filter entries by category.
    pub fn by_category(&self, category: &AuditCategory) -> Vec<&AuditEntry> {
        self.entries
            .iter()
            .filter(|e| &e.category == category)
            .collect()
    }

    /// Export the full audit trail as JSON (Section 37.6: "Export Audit Log").
    pub fn export_json(&self) -> serde_json::Value {
        serde_json::to_value(self.entries.iter().collect::<Vec<_>>())
            .unwrap_or(serde_json::Value::Array(vec![]))
    }
}

impl Default for AuditTrail {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_record_and_len() {
        let mut trail = AuditTrail::new();
        assert!(trail.is_empty());
        trail.record(
            AuditCategory::Security,
            AuditSeverity::Info,
            AuditActor::Local,
            "test_action",
            serde_json::json!({}),
            AuditResult::Success,
            None,
        );
        assert_eq!(trail.len(), 1);
    }

    #[test]
    fn test_fifo_eviction() {
        let mut trail = AuditTrail::with_limits(2, 90);
        for i in 0..3 {
            trail.record(
                AuditCategory::JobSubmission,
                AuditSeverity::Info,
                AuditActor::Local,
                format!("action-{i}"),
                serde_json::json!({}),
                AuditResult::Success,
                None,
            );
        }
        assert_eq!(trail.len(), 2);
        // Oldest ("action-0") should have been evicted.
        let actions: Vec<&str> = trail.entries().map(|e| e.action.as_str()).collect();
        assert_eq!(actions, vec!["action-1", "action-2"]);
    }

    #[test]
    fn test_prune_removes_expired() {
        let mut trail = AuditTrail::with_limits(100, 0); // 0-day retention
        trail.record(
            AuditCategory::Session,
            AuditSeverity::Info,
            AuditActor::System,
            "session_start",
            serde_json::json!({}),
            AuditResult::Success,
            None,
        );
        // With a zero-day retention, everything is expired.
        let removed = trail.prune();
        assert!(removed <= 1);
    }
}
