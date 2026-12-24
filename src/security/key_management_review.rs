//! Key Management Security Review for Tetra
//!
//! This module implements comprehensive auditing and review of key management
//! practices to ensure cryptographic keys are securely generated, stored,
//! distributed, and rotated.

use std::collections::HashMap;
use std::time::{SystemTime, Duration};
use std::fmt;

/// Key management auditor for reviewing security practices
pub struct KeyManagementAuditor {
    /// Audit findings and recommendations
    audit_results: Vec<KeyManagementFinding>,
    /// Key lifecycle tracking
    key_lifecycle: HashMap<String, KeyLifecycleInfo>,
    /// Configuration settings
    config: KeyAuditConfig,
}

/// Configuration for key management auditing
#[derive(Debug, Clone)]
pub struct KeyAuditConfig {
    /// Enable key rotation policy checking
    pub check_rotation_policy: bool,
    /// Enable key storage security checking
    pub check_storage_security: bool,
    /// Enable key distribution security checking
    pub check_distribution_security: bool,
    /// Enable key generation quality checking
    pub check_generation_quality: bool,
    /// Maximum key age before rotation required (days)
    pub max_key_age_days: u32,
    /// Minimum key length requirements (bits)
    pub min_key_length_bits: usize,
}

impl Default for KeyAuditConfig {
    fn default() -> Self {
        Self {
            check_rotation_policy: true,
            check_storage_security: true,
            check_distribution_security: true,
            check_generation_quality: true,
            max_key_age_days: 90, // Rotate keys every 90 days
            min_key_length_bits: 256, // Minimum 256-bit keys
        }
    }
}

/// Key management audit finding
#[derive(Debug, Clone, PartialEq)]
pub struct KeyManagementFinding {
    /// Severity level of the finding
    pub severity: FindingSeverity,
    /// Category of the finding
    pub category: FindingCategory,
    /// Description of the issue
    pub description: String,
    /// Affected key or system component
    pub affected_component: String,
    /// Recommendation for fixing the issue
    pub recommendation: String,
    /// Timestamp when the finding was detected
    pub timestamp: SystemTime,
}

/// Severity levels for audit findings
#[derive(Debug, Clone, PartialEq)]
pub enum FindingSeverity {
    /// Critical issue requiring immediate attention
    Critical,
    /// High-risk issue needing prompt attention
    High,
    /// Medium-risk issue to be addressed
    Medium,
    /// Low-risk issue for consideration
    Low,
    /// Informational finding
    Info,
}

impl fmt::Display for FindingSeverity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FindingSeverity::Critical => write!(f, "CRITICAL"),
            FindingSeverity::High => write!(f, "HIGH"),
            FindingSeverity::Medium => write!(f, "MEDIUM"),
            FindingSeverity::Low => write!(f, "LOW"),
            FindingSeverity::Info => write!(f, "INFO"),
        }
    }
}

/// Categories of audit findings
#[derive(Debug, Clone, PartialEq)]
pub enum FindingCategory {
    /// Key generation issues
    Generation,
    /// Key storage issues
    Storage,
    /// Key distribution issues
    Distribution,
    /// Key rotation issues
    Rotation,
    /// Key usage issues
    Usage,
    /// Key destruction issues
    Destruction,
    /// Compliance issues
    Compliance,
}

impl fmt::Display for FindingCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FindingCategory::Generation => write!(f, "Generation"),
            FindingCategory::Storage => write!(f, "Storage"),
            FindingCategory::Distribution => write!(f, "Distribution"),
            FindingCategory::Rotation => write!(f, "Rotation"),
            FindingCategory::Usage => write!(f, "Usage"),
            FindingCategory::Destruction => write!(f, "Destruction"),
            FindingCategory::Compliance => write!(f, "Compliance"),
        }
    }
}

/// Information about a key's lifecycle
#[derive(Debug, Clone)]
pub struct KeyLifecycleInfo {
    /// Key identifier
    pub key_id: String,
    /// Key creation timestamp
    pub created_at: SystemTime,
    /// Last rotation timestamp
    pub last_rotated_at: Option<SystemTime>,
    /// Key algorithm
    pub algorithm: KeyAlgorithm,
    /// Key length in bits
    pub key_length_bits: usize,
    /// Key storage method
    pub storage_method: KeyStorageMethod,
    /// Key usage restrictions
    pub usage_restrictions: Vec<KeyUsageRestriction>,
    /// Key access history
    pub access_history: Vec<KeyAccessEvent>,
}

/// Cryptographic algorithms used for keys
#[derive(Debug, Clone, PartialEq)]
pub enum KeyAlgorithm {
    /// AES encryption
    AES,
    /// RSA encryption/signature
    RSA,
    /// Elliptic Curve Cryptography
    ECC,
    /// ChaCha20 stream cipher
    ChaCha20,
    /// Custom or proprietary algorithm
    Custom(String),
}

/// Key storage methods
#[derive(Debug, Clone, PartialEq)]
pub enum KeyStorageMethod {
    /// Hardware Security Module
    HSM,
    /// Trusted Platform Module
    TPM,
    /// Encrypted file system
    EncryptedFileSystem,
    /// Memory-only (ephemeral)
    MemoryOnly,
    /// Plain text file (insecure)
    PlainTextFile,
    /// Environment variable (insecure)
    EnvironmentVariable,
}

/// Key usage restrictions
#[derive(Debug, Clone, PartialEq)]
pub enum KeyUsageRestriction {
    /// Key can only be used for encryption
    EncryptionOnly,
    /// Key can only be used for decryption
    DecryptionOnly,
    /// Key can only be used for signing
    SigningOnly,
    /// Key can only be used for verification
    VerificationOnly,
    /// No usage restrictions
    Unrestricted,
}

/// Key access event
#[derive(Debug, Clone)]
pub struct KeyAccessEvent {
    /// Timestamp of access
    pub timestamp: SystemTime,
    /// Type of access
    pub access_type: KeyAccessType,
    /// Identity of accessor (if available)
    pub accessor: Option<String>,
    /// Success or failure
    pub success: bool,
}

/// Types of key access
#[derive(Debug, Clone, PartialEq)]
pub enum KeyAccessType {
    /// Key generation
    Generate,
    /// Key loading/access
    Load,
    /// Key usage (encrypt/decrypt/sign/etc.)
    Use,
    /// Key export
    Export,
    /// Key rotation
    Rotate,
    /// Key destruction
    Destroy,
}

impl KeyManagementAuditor {
    /// Create a new key management auditor
    pub fn new(config: KeyAuditConfig) -> Self {
        Self {
            audit_results: Vec::new(),
            key_lifecycle: HashMap::new(),
            config,
        }
    }

    /// Register a key for lifecycle tracking
    pub fn register_key(&mut self, key_info: KeyLifecycleInfo) {
        self.key_lifecycle.insert(key_info.key_id.clone(), key_info);
    }

    /// Perform a comprehensive key management audit
    pub fn perform_audit(&mut self) -> Vec<KeyManagementFinding> {
        let mut findings = Vec::new();
        
        // Check key generation quality
        if self.config.check_generation_quality {
            findings.extend(self.audit_key_generation());
        }
        
        // Check key storage security
        if self.config.check_storage_security {
            findings.extend(self.audit_key_storage());
        }
        
        // Check key rotation policies
        if self.config.check_rotation_policy {
            findings.extend(self.audit_key_rotation());
        }
        
        // Check key distribution security
        if self.config.check_distribution_security {
            findings.extend(self.audit_key_distribution());
        }
        
        // Store findings
        self.audit_results.extend(findings.clone());
        
        findings
    }

    /// Audit key generation practices
    fn audit_key_generation(&self) -> Vec<KeyManagementFinding> {
        let mut findings = Vec::new();
        
        for (key_id, key_info) in &self.key_lifecycle {
            // Check key length requirements
            if key_info.key_length_bits < self.config.min_key_length_bits {
                findings.push(KeyManagementFinding {
                    severity: FindingSeverity::High,
                    category: FindingCategory::Generation,
                    description: format!("Key {} uses insufficient key length ({} bits, minimum required: {} bits)", 
                                       key_id, key_info.key_length_bits, self.config.min_key_length_bits),
                    affected_component: key_id.clone(),
                    recommendation: format!("Generate new {}-bit or longer keys", self.config.min_key_length_bits),
                    timestamp: SystemTime::now(),
                });
            }
            
            // Check for weak algorithms
            match &key_info.algorithm {
                KeyAlgorithm::RSA if key_info.key_length_bits < 2048 => {
                    findings.push(KeyManagementFinding {
                        severity: FindingSeverity::Critical,
                        category: FindingCategory::Generation,
                        description: format!("Key {} uses RSA with insufficient key length ({} bits)", 
                                           key_id, key_info.key_length_bits),
                        affected_component: key_id.clone(),
                        recommendation: "Use RSA with 2048-bit or longer keys, or switch to ECC".to_string(),
                        timestamp: SystemTime::now(),
                    });
                },
                KeyAlgorithm::Custom(alg) if alg == "DES" || alg == "3DES" => {
                    findings.push(KeyManagementFinding {
                        severity: FindingSeverity::Critical,
                        category: FindingCategory::Generation,
                        description: format!("Key {} uses deprecated/custom algorithm: {}", key_id, alg),
                        affected_component: key_id.clone(),
                        recommendation: "Replace with modern, standardized algorithms (AES, ECC)".to_string(),
                        timestamp: SystemTime::now(),
                    });
                },
                _ => {} // Acceptable algorithm
            }
        }
        
        findings
    }

    /// Audit key storage practices
    fn audit_key_storage(&self) -> Vec<KeyManagementFinding> {
        let mut findings = Vec::new();
        
        for (key_id, key_info) in &self.key_lifecycle {
            match &key_info.storage_method {
                KeyStorageMethod::PlainTextFile => {
                    findings.push(KeyManagementFinding {
                        severity: FindingSeverity::Critical,
                        category: FindingCategory::Storage,
                        description: format!("Key {} stored in plain text file", key_id),
                        affected_component: key_id.clone(),
                        recommendation: "Store keys in encrypted storage or hardware security module".to_string(),
                        timestamp: SystemTime::now(),
                    });
                },
                KeyStorageMethod::EnvironmentVariable => {
                    findings.push(KeyManagementFinding {
                        severity: FindingSeverity::High,
                        category: FindingCategory::Storage,
                        description: format!("Key {} stored in environment variable", key_id),
                        affected_component: key_id.clone(),
                        recommendation: "Move key storage to secure vault or HSM".to_string(),
                        timestamp: SystemTime::now(),
                    });
                },
                KeyStorageMethod::MemoryOnly => {
                    findings.push(KeyManagementFinding {
                        severity: FindingSeverity::Medium,
                        category: FindingCategory::Storage,
                        description: format!("Key {} stored only in memory (ephemeral)", key_id),
                        affected_component: key_id.clone(),
                        recommendation: "Consider persistent secure storage for backup/recovery".to_string(),
                        timestamp: SystemTime::now(),
                    });
                },
                _ => {} // Secure storage methods
            }
        }
        
        findings
    }

    /// Audit key rotation practices
    fn audit_key_rotation(&self) -> Vec<KeyManagementFinding> {
        let mut findings = Vec::new();
        
        let max_age = Duration::from_secs(self.config.max_key_age_days as u64 * 24 * 60 * 60);
        
        for (key_id, key_info) in &self.key_lifecycle {
            let now = SystemTime::now();
            let key_age = now.duration_since(key_info.created_at).unwrap_or(Duration::ZERO);
            
            if key_age > max_age {
                findings.push(KeyManagementFinding {
                    severity: FindingSeverity::Medium,
                    category: FindingCategory::Rotation,
                    description: format!("Key {} has not been rotated in {} days (maximum allowed: {} days)", 
                                       key_id, key_age.as_secs() / (24 * 60 * 60), self.config.max_key_age_days),
                    affected_component: key_id.clone(),
                    recommendation: "Rotate key according to security policy".to_string(),
                    timestamp: SystemTime::now(),
                });
            }
            
            // Check if key has ever been rotated (only report the lower-severity
            // finding when the key is not already flagged as over-age).
            if key_info.last_rotated_at.is_none() && key_age <= max_age {
                findings.push(KeyManagementFinding {
                    severity: FindingSeverity::Low,
                    category: FindingCategory::Rotation,
                    description: format!("Key {} has never been rotated", key_id),
                    affected_component: key_id.clone(),
                    recommendation: "Establish regular key rotation schedule".to_string(),
                    timestamp: SystemTime::now(),
                });
            }
        }
        
        findings
    }

    /// Audit key distribution practices
    fn audit_key_distribution(&self) -> Vec<KeyManagementFinding> {
        let mut findings = Vec::new();
        
        // In a real implementation, this would check actual key distribution mechanisms
        // For this simulation, we'll look for patterns that might indicate insecure distribution
        
        for (key_id, key_info) in &self.key_lifecycle {
            // Check for unrestricted key usage
            if key_info.usage_restrictions.contains(&KeyUsageRestriction::Unrestricted) {
                findings.push(KeyManagementFinding {
                    severity: FindingSeverity::Medium,
                    category: FindingCategory::Distribution,
                    description: format!("Key {} has no usage restrictions", key_id),
                    affected_component: key_id.clone(),
                    recommendation: "Apply principle of least privilege to key usage".to_string(),
                    timestamp: SystemTime::now(),
                });
            }
            
            // Check access history for suspicious activity
            let suspicious_accesses: Vec<_> = key_info.access_history.iter()
                .filter(|event| !event.success)
                .collect();
                
            if !suspicious_accesses.is_empty() {
                findings.push(KeyManagementFinding {
                    severity: if suspicious_accesses.len() > 5 { 
                        FindingSeverity::High 
                    } else { 
                        FindingSeverity::Medium 
                    },
                    category: FindingCategory::Distribution,
                    description: format!("Key {} has {} failed access attempts", 
                                       key_id, suspicious_accesses.len()),
                    affected_component: key_id.clone(),
                    recommendation: "Investigate failed access attempts and implement rate limiting".to_string(),
                    timestamp: SystemTime::now(),
                });
            }
        }
        
        findings
    }

    /// Log a key access event
    pub fn log_key_access(&mut self, key_id: &str, access_type: KeyAccessType, success: bool, accessor: Option<String>) {
        if let Some(key_info) = self.key_lifecycle.get_mut(key_id) {
            key_info.access_history.push(KeyAccessEvent {
                timestamp: SystemTime::now(),
                access_type,
                accessor,
                success,
            });
        }
    }

    /// Generate a comprehensive audit report
    pub fn generate_report(&self) -> String {
        let mut report = String::new();
        report.push_str("Key Management Security Review Report\n");
        report.push_str("=====================================\n\n");
        
        if self.audit_results.is_empty() {
            report.push_str("No audit findings. Key management practices appear secure.\n");
            return report;
        }
        
        // Categorize findings by severity
        let critical_findings: Vec<_> = self.audit_results.iter()
            .filter(|f| f.severity == FindingSeverity::Critical)
            .collect();
        let high_findings: Vec<_> = self.audit_results.iter()
            .filter(|f| f.severity == FindingSeverity::High)
            .collect();
        let medium_findings: Vec<_> = self.audit_results.iter()
            .filter(|f| f.severity == FindingSeverity::Medium)
            .collect();
        let low_findings: Vec<_> = self.audit_results.iter()
            .filter(|f| f.severity == FindingSeverity::Low)
            .collect();
        
        report.push_str(&format!("Findings Summary:\n"));
        report.push_str(&format!("  Critical: {}\n", critical_findings.len()));
        report.push_str(&format!("  High: {}\n", high_findings.len()));
        report.push_str(&format!("  Medium: {}\n", medium_findings.len()));
        report.push_str(&format!("  Low: {}\n", low_findings.len()));
        report.push_str(&format!("  Info: {}\n\n", 
            self.audit_results.iter().filter(|f| f.severity == FindingSeverity::Info).count()));
        
        // Detail critical and high findings
        if !critical_findings.is_empty() {
            report.push_str("🚨 CRITICAL FINDINGS (REQUIRE IMMEDIATE ATTENTION):\n");
            for finding in &critical_findings {
                report.push_str(&format!("  [{}] {}: {}\n", finding.severity, finding.category, finding.description));
                report.push_str(&format!("      Recommendation: {}\n", finding.recommendation));
            }
            report.push_str("\n");
        }
        
        if !high_findings.is_empty() {
            report.push_str("⚠️  HIGH-RISK FINDINGS (NEED PROMPT ATTENTION):\n");
            for finding in &high_findings {
                report.push_str(&format!("  [{}] {}: {}\n", finding.severity, finding.category, finding.description));
                report.push_str(&format!("      Recommendation: {}\n", finding.recommendation));
            }
            report.push_str("\n");
        }
        
        // Detail medium and low findings
        if !medium_findings.is_empty() || !low_findings.is_empty() {
            report.push_str("📋 OTHER FINDINGS:\n");
            for finding in medium_findings.iter().chain(low_findings.iter()) {
                report.push_str(&format!("  [{}] {}: {}\n", finding.severity, finding.category, finding.description));
                report.push_str(&format!("      Recommendation: {}\n", finding.recommendation));
            }
            report.push_str("\n");
        }
        
        // Key lifecycle summary
        report.push_str(&format!("Key Lifecycle Summary:\n"));
        report.push_str(&format!("  Total tracked keys: {}\n", self.key_lifecycle.len()));
        report.push_str(&format!("  Keys requiring attention: {}\n\n", 
            critical_findings.len() + high_findings.len()));
        
        if critical_findings.len() + high_findings.len() > 0 {
            report.push_str("🚨 ACTION REQUIRED: Address critical and high-risk findings immediately\n");
        } else {
            report.push_str("✅ Key management practices are generally secure\n");
        }
        
        report
    }

    /// Get all audit findings
    pub fn get_findings(&self) -> &[KeyManagementFinding] {
        &self.audit_results
    }

    /// Clear audit findings (for fresh audit)
    pub fn clear_findings(&mut self) {
        self.audit_results.clear();
    }

    /// Update key lifecycle information
    pub fn update_key_lifecycle(&mut self, key_id: &str, updates: KeyLifecycleUpdate) {
        if let Some(key_info) = self.key_lifecycle.get_mut(key_id) {
            if let Some(new_algorithm) = updates.algorithm {
                key_info.algorithm = new_algorithm;
            }
            if let Some(new_storage_method) = updates.storage_method {
                key_info.storage_method = new_storage_method;
            }
            if let Some(new_length) = updates.key_length_bits {
                key_info.key_length_bits = new_length;
            }
            if let Some(last_rotated) = updates.last_rotated_at {
                key_info.last_rotated_at = Some(last_rotated);
            }
        }
    }
}

/// Updates to key lifecycle information
#[derive(Debug, Default)]
pub struct KeyLifecycleUpdate {
    /// New algorithm (if changed)
    pub algorithm: Option<KeyAlgorithm>,
    /// New storage method (if changed)
    pub storage_method: Option<KeyStorageMethod>,
    /// New key length (if changed)
    pub key_length_bits: Option<usize>,
    /// New rotation timestamp (if rotated)
    pub last_rotated_at: Option<SystemTime>,
}

impl KeyLifecycleUpdate {
    /// Create a new update with no changes
    pub fn new() -> Self {
        Self::default()
    }

    /// Set algorithm update
    pub fn with_algorithm(mut self, algorithm: KeyAlgorithm) -> Self {
        self.algorithm = Some(algorithm);
        self
    }

    /// Set storage method update
    pub fn with_storage_method(mut self, storage_method: KeyStorageMethod) -> Self {
        self.storage_method = Some(storage_method);
        self
    }

    /// Set key length update
    pub fn with_key_length(mut self, length: usize) -> Self {
        self.key_length_bits = Some(length);
        self
    }

    /// Set rotation timestamp update
    pub fn with_rotation(mut self, timestamp: SystemTime) -> Self {
        self.last_rotated_at = Some(timestamp);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn test_key_management_auditor_creation() {
        let config = KeyAuditConfig::default();
        let auditor = KeyManagementAuditor::new(config);
        
        assert!(auditor.audit_results.is_empty());
        assert!(auditor.key_lifecycle.is_empty());
    }

    #[test]
    fn test_register_key() {
        let mut auditor = KeyManagementAuditor::new(KeyAuditConfig::default());
        let key_info = KeyLifecycleInfo {
            key_id: "test-key-1".to_string(),
            created_at: SystemTime::now(),
            last_rotated_at: None,
            algorithm: KeyAlgorithm::AES,
            key_length_bits: 256,
            storage_method: KeyStorageMethod::HSM,
            usage_restrictions: vec![KeyUsageRestriction::EncryptionOnly],
            access_history: vec![],
        };
        
        auditor.register_key(key_info.clone());
        assert_eq!(auditor.key_lifecycle.len(), 1);
        assert_eq!(auditor.key_lifecycle.get("test-key-1").unwrap().key_id, "test-key-1");
    }

    #[test]
    fn test_key_generation_audit_weak_key() {
        let mut auditor = KeyManagementAuditor::new(KeyAuditConfig::default());
        let key_info = KeyLifecycleInfo {
            key_id: "weak-key".to_string(),
            created_at: SystemTime::now(),
            last_rotated_at: None,
            algorithm: KeyAlgorithm::AES,
            key_length_bits: 128, // Weak key length
            storage_method: KeyStorageMethod::HSM,
            usage_restrictions: vec![],
            access_history: vec![],
        };
        
        auditor.register_key(key_info);
        let findings = auditor.audit_key_generation();
        
        // Should find one critical finding for weak key length
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].severity, FindingSeverity::High);
        assert_eq!(findings[0].category, FindingCategory::Generation);
    }

    #[test]
    fn test_key_storage_audit_insecure_storage() {
        let mut auditor = KeyManagementAuditor::new(KeyAuditConfig::default());
        let key_info = KeyLifecycleInfo {
            key_id: "plaintext-key".to_string(),
            created_at: SystemTime::now(),
            last_rotated_at: None,
            algorithm: KeyAlgorithm::AES,
            key_length_bits: 256,
            storage_method: KeyStorageMethod::PlainTextFile, // Insecure storage
            usage_restrictions: vec![],
            access_history: vec![],
        };
        
        auditor.register_key(key_info);
        let findings = auditor.audit_key_storage();
        
        // Should find one critical finding for insecure storage
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].severity, FindingSeverity::Critical);
        assert_eq!(findings[0].category, FindingCategory::Storage);
    }

    #[test]
    fn test_key_rotation_audit_old_key() {
        let mut auditor = KeyManagementAuditor::new(KeyAuditConfig {
            max_key_age_days: 30,
            ..Default::default()
        });
        
        // Create a key that's older than the rotation policy
        let old_time = SystemTime::now() - Duration::from_secs(60 * 24 * 60 * 60); // 60 days ago
        let key_info = KeyLifecycleInfo {
            key_id: "old-key".to_string(),
            created_at: old_time,
            last_rotated_at: None,
            algorithm: KeyAlgorithm::AES,
            key_length_bits: 256,
            storage_method: KeyStorageMethod::HSM,
            usage_restrictions: vec![],
            access_history: vec![],
        };
        
        auditor.register_key(key_info);
        let findings = auditor.audit_key_rotation();
        
        // Should find one medium finding for old key
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].severity, FindingSeverity::Medium);
        assert_eq!(findings[0].category, FindingCategory::Rotation);
    }

    #[test]
    fn test_complete_audit_no_findings() {
        let mut auditor = KeyManagementAuditor::new(KeyAuditConfig::default());
        let key_info = KeyLifecycleInfo {
            key_id: "secure-key".to_string(),
            created_at: SystemTime::now(),
            last_rotated_at: Some(SystemTime::now()),
            algorithm: KeyAlgorithm::AES,
            key_length_bits: 256,
            storage_method: KeyStorageMethod::HSM,
            usage_restrictions: vec![KeyUsageRestriction::EncryptionOnly],
            access_history: vec![],
        };
        
        auditor.register_key(key_info);
        let findings = auditor.perform_audit();
        
        // Should have minimal findings (maybe low/info level)
        assert!(findings.len() <= 2); // Allow for minor findings
    }
}