//! Static Analysis for Security Issues
//!
//! Provides static analysis capabilities for detecting security vulnerabilities
//! in Tetra programs before execution.

use std::collections::{HashMap, HashSet};
use std::fmt;

/// Severity level for security issues
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    /// Low severity issue
    Low,
    /// Medium severity issue
    Medium,
    /// High severity issue
    High,
    /// Critical severity issue
    Critical,
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Severity::Low => write!(f, "Low"),
            Severity::Medium => write!(f, "Medium"),
            Severity::High => write!(f, "High"),
            Severity::Critical => write!(f, "Critical"),
        }
    }
}

/// Type of security issue detected
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SecurityIssueType {
    /// Potential buffer overflow
    BufferOverflow,
    /// Unvalidated input
    UnvalidatedInput,
    /// Weak cryptography
    WeakCryptography,
    /// Improper error handling
    ImproperErrorHandling,
    /// Information leakage
    InformationLeakage,
    /// Race condition
    RaceCondition,
    /// Insecure phase transition
    InsecurePhaseTransition,
    /// Weak key management
    WeakKeyManagement,
    /// Side channel vulnerability
    SideChannelVulnerability,
    /// Improper access control
    ImproperAccessControl,
}

impl fmt::Display for SecurityIssueType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SecurityIssueType::BufferOverflow => write!(f, "Buffer Overflow"),
            SecurityIssueType::UnvalidatedInput => write!(f, "Unvalidated Input"),
            SecurityIssueType::WeakCryptography => write!(f, "Weak Cryptography"),
            SecurityIssueType::ImproperErrorHandling => write!(f, "Improper Error Handling"),
            SecurityIssueType::InformationLeakage => write!(f, "Information Leakage"),
            SecurityIssueType::RaceCondition => write!(f, "Race Condition"),
            SecurityIssueType::InsecurePhaseTransition => write!(f, "Insecure Phase Transition"),
            SecurityIssueType::WeakKeyManagement => write!(f, "Weak Key Management"),
            SecurityIssueType::SideChannelVulnerability => write!(f, "Side Channel Vulnerability"),
            SecurityIssueType::ImproperAccessControl => write!(f, "Improper Access Control"),
        }
    }
}

/// Represents a security issue found during analysis
#[derive(Debug, Clone)]
pub struct SecurityIssue {
    /// Type of security issue
    pub issue_type: SecurityIssueType,
    /// Severity level
    pub severity: Severity,
    /// Location in the source code
    pub location: String,
    /// Description of the issue
    pub description: String,
    /// Recommendation for fixing the issue
    pub recommendation: String,
    /// Line number where the issue was found
    pub line_number: usize,
}

impl fmt::Display for SecurityIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {} at {}:{}", 
               self.severity, 
               self.issue_type, 
               self.location, 
               self.line_number)?;
        write!(f, "\n  Description: {}", self.description)?;
        write!(f, "\n  Recommendation: {}", self.recommendation)?;
        Ok(())
    }
}

/// Static analyzer for Tetra programs
pub struct StaticAnalyzer {
    /// Issues found during analysis
    issues: Vec<SecurityIssue>,
    /// Files analyzed
    analyzed_files: HashSet<String>,
    /// Configuration for analysis
    config: AnalysisConfig,
}

/// Configuration for static analysis
#[derive(Debug, Clone)]
pub struct AnalysisConfig {
    /// Whether to check for buffer overflows
    pub check_buffer_overflows: bool,
    /// Whether to check for unvalidated inputs
    pub check_unvalidated_inputs: bool,
    /// Whether to check for weak cryptography
    pub check_weak_cryptography: bool,
    /// Whether to check for insecure phase transitions
    pub check_insecure_phase_transitions: bool,
    /// Whether to check for side channel vulnerabilities
    pub check_side_channels: bool,
    /// Whether to check for weak key management
    pub check_weak_key_management: bool,
}

impl Default for AnalysisConfig {
    fn default() -> Self {
        Self {
            check_buffer_overflows: true,
            check_unvalidated_inputs: true,
            check_weak_cryptography: true,
            check_insecure_phase_transitions: true,
            check_side_channels: true,
            check_weak_key_management: true,
        }
    }
}

impl StaticAnalyzer {
    /// Create a new static analyzer
    pub fn new() -> Self {
        Self {
            issues: Vec::new(),
            analyzed_files: HashSet::new(),
            config: AnalysisConfig::default(),
        }
    }

    /// Create a new static analyzer with custom configuration
    pub fn with_config(config: AnalysisConfig) -> Self {
        Self {
            issues: Vec::new(),
            analyzed_files: HashSet::new(),
            config,
        }
    }

    /// Analyze a source file for security issues
    pub fn analyze_file(&mut self, filepath: &str, content: &str) {
        self.analyzed_files.insert(filepath.to_string());
        
        // Split content into lines for line-based analysis
        let lines: Vec<&str> = content.lines().collect();
        
        // Perform various security checks
        if self.config.check_buffer_overflows {
            self.check_buffer_overflows(filepath, &lines);
        }
        
        if self.config.check_unvalidated_inputs {
            self.check_unvalidated_inputs(filepath, &lines);
        }
        
        if self.config.check_weak_cryptography {
            self.check_weak_cryptography(filepath, &lines);
        }
        
        if self.config.check_insecure_phase_transitions {
            self.check_insecure_phase_transitions(filepath, &lines);
        }
        
        if self.config.check_side_channels {
            self.check_side_channel_vulnerabilities(filepath, &lines);
        }
        
        if self.config.check_weak_key_management {
            self.check_weak_key_management(filepath, &lines);
        }
    }

    /// Check for potential buffer overflow vulnerabilities
    fn check_buffer_overflows(&mut self, filepath: &str, lines: &[&str]) {
        for (line_idx, line) in lines.iter().enumerate() {
            // Look for potentially unsafe array accesses
            if line.contains("[") && line.contains("]") && !line.contains(".get(") {
                // Check if it's a raw array access without bounds checking
                if line.contains("let") || line.contains("=") {
                    self.issues.push(SecurityIssue {
                        issue_type: SecurityIssueType::BufferOverflow,
                        severity: Severity::High,
                        location: filepath.to_string(),
                        description: "Potential buffer overflow due to unchecked array access".to_string(),
                        recommendation: "Use safe array access methods like .get() or .get_mut() with proper bounds checking".to_string(),
                        line_number: line_idx + 1,
                    });
                }
            }
        }
    }

    /// Check for unvalidated input vulnerabilities
    fn check_unvalidated_inputs(&mut self, filepath: &str, lines: &[&str]) {
        let input_functions = ["read_input", "get_user_input", "receive_data", "parse_input"];
        
        for (line_idx, line) in lines.iter().enumerate() {
            for func in &input_functions {
                if line.contains(func) && !line.contains("validate") && !line.contains("sanitize") {
                    self.issues.push(SecurityIssue {
                        issue_type: SecurityIssueType::UnvalidatedInput,
                        severity: Severity::Medium,
                        location: filepath.to_string(),
                        description: format!("Input from '{}' is not validated or sanitized", func),
                        recommendation: "Add input validation and sanitization before processing".to_string(),
                        line_number: line_idx + 1,
                    });
                }
            }
        }
    }

    /// Check for weak cryptography usage
    fn check_weak_cryptography(&mut self, filepath: &str, lines: &[&str]) {
        let weak_crypto_patterns = [
            "md5", "sha1", "des", "rc4", "aes_128_ecb", 
            "weak_encrypt", "simple_encrypt"
        ];
        
        for (line_idx, line) in lines.iter().enumerate() {
            let line_lower = line.to_lowercase();
            for pattern in &weak_crypto_patterns {
                if line_lower.contains(pattern) {
                    self.issues.push(SecurityIssue {
                        issue_type: SecurityIssueType::WeakCryptography,
                        severity: Severity::High,
                        location: filepath.to_string(),
                        description: format!("Weak cryptographic algorithm '{}' detected", pattern),
                        recommendation: "Use strong cryptographic algorithms like AES-256-GCM or ChaCha20-Poly1305".to_string(),
                        line_number: line_idx + 1,
                    });
                }
            }
        }
    }

    /// Check for insecure phase transitions
    fn check_insecure_phase_transitions(&mut self, filepath: &str, lines: &[&str]) {
        let transition_keywords = ["jump_phase", "transition_to", "switch_phase"];
        
        for (line_idx, line) in lines.iter().enumerate() {
            for keyword in &transition_keywords {
                if line.contains(keyword) && !line.contains("validate") && !line.contains("check") {
                    self.issues.push(SecurityIssue {
                        issue_type: SecurityIssueType::InsecurePhaseTransition,
                        severity: Severity::Medium,
                        location: filepath.to_string(),
                        description: "Phase transition without proper validation".to_string(),
                        recommendation: "Validate phase transitions and ensure proper authorization".to_string(),
                        line_number: line_idx + 1,
                    });
                }
            }
        }
    }

    /// Check for potential side channel vulnerabilities
    fn check_side_channel_vulnerabilities(&mut self, filepath: &str, lines: &[&str]) {
        let side_channel_patterns = [
            "timing", "time_based", "measure_time", "benchmark",
            "short_circuit", "early_return", "compare_secret"
        ];
        
        for (line_idx, line) in lines.iter().enumerate() {
            let line_lower = line.to_lowercase();
            for pattern in &side_channel_patterns {
                if line_lower.contains(pattern) {
                    self.issues.push(SecurityIssue {
                        issue_type: SecurityIssueType::SideChannelVulnerability,
                        severity: Severity::Medium,
                        location: filepath.to_string(),
                        description: format!("Potential side channel vulnerability related to '{}'", pattern),
                        recommendation: "Use constant-time comparison functions and avoid timing-based logic".to_string(),
                        line_number: line_idx + 1,
                    });
                }
            }
        }
    }

    /// Check for weak key management practices
    fn check_weak_key_management(&mut self, filepath: &str, lines: &[&str]) {
        let weak_key_patterns = [
            "hardcoded_key", "secret=", "secret =", "password=", "password =",
            "key=", "key =", "api_key", "private_key", "master_key", "admin_key",
            "secret", "password",
        ];
        
        for (line_idx, line) in lines.iter().enumerate() {
            let line_lower = line.to_lowercase();
            for pattern in &weak_key_patterns {
                if line_lower.contains(pattern) && !line_lower.contains("env!") && !line_lower.contains("config") {
                    self.issues.push(SecurityIssue {
                        issue_type: SecurityIssueType::WeakKeyManagement,
                        severity: Severity::Critical,
                        location: filepath.to_string(),
                        description: format!("Hardcoded secret or key '{}' detected", pattern),
                        recommendation: "Use secure key management system or environment variables".to_string(),
                        line_number: line_idx + 1,
                    });
                }
            }
        }
    }

    /// Get all security issues found
    pub fn get_issues(&self) -> &[SecurityIssue] {
        &self.issues
    }

    /// Get issues grouped by severity
    pub fn get_issues_by_severity(&self) -> HashMap<Severity, Vec<&SecurityIssue>> {
        let mut issues_by_severity: HashMap<Severity, Vec<&SecurityIssue>> = HashMap::new();
        
        for issue in &self.issues {
            issues_by_severity.entry(issue.severity.clone())
                .or_insert_with(Vec::new)
                .push(issue);
        }
        
        issues_by_severity
    }

    /// Generate a security report
    pub fn generate_security_report(&self) -> String {
        let mut report = String::new();
        report.push_str("Security Analysis Report\n");
        report.push_str("========================\n\n");
        
        report.push_str(&format!("Files analyzed: {}\n", self.analyzed_files.len()));
        report.push_str(&format!("Issues found: {}\n\n", self.issues.len()));
        
        if !self.issues.is_empty() {
            report.push_str("Issues by Severity:\n");
            
            // Group issues by severity
            let issues_by_severity = self.get_issues_by_severity();
            
            // Display in order of severity (Critical to Low)
            let severities = [
                Severity::Critical,
                Severity::High,
                Severity::Medium,
                Severity::Low,
            ];
            
            for severity in &severities {
                if let Some(issues) = issues_by_severity.get(severity) {
                    if !issues.is_empty() {
                        report.push_str(&format!("\n{} Issues ({}):\n", severity, issues.len()));
                        for issue in issues {
                            report.push_str(&format!("  - {}\n", issue));
                        }
                    }
                }
            }
        } else {
            report.push_str("No security issues found.\n");
        }
        
        report
    }

    /// Clear all analysis results
    pub fn clear_results(&mut self) {
        self.issues.clear();
        self.analyzed_files.clear();
    }

    /// Get count of issues by type
    pub fn get_issue_counts(&self) -> HashMap<SecurityIssueType, usize> {
        let mut counts: HashMap<SecurityIssueType, usize> = HashMap::new();
        
        for issue in &self.issues {
            *counts.entry(issue.issue_type.clone()).or_insert(0) += 1;
        }
        
        counts
    }
}

/// Helper functions for static analysis
pub mod helpers {
    use super::*;
    
    /// Check if a line contains a function call
    pub fn is_function_call(line: &str) -> bool {
        line.contains("(") && line.contains(")") && line.contains(";")
    }
    
    /// Check if a line contains a variable declaration
    pub fn is_variable_declaration(line: &str) -> bool {
        line.trim_start().starts_with("let ") || line.trim_start().starts_with("const ")
    }
    
    /// Check if a line contains a potential security-sensitive operation
    pub fn is_security_sensitive(line: &str) -> bool {
        let sensitive_keywords = [
            "encrypt", "decrypt", "hash", "sign", "verify",
            "key", "password", "secret", "token", "auth"
        ];
        
        let line_lower = line.to_lowercase();
        sensitive_keywords.iter().any(|keyword| line_lower.contains(keyword))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_analyzer_creation() {
        let analyzer = StaticAnalyzer::new();
        assert_eq!(analyzer.issues.len(), 0);
        assert_eq!(analyzer.analyzed_files.len(), 0);
    }

    #[test]
    fn test_buffer_overflow_detection() {
        let mut analyzer = StaticAnalyzer::new();
        let test_code = r#"
        let arr = [1, 2, 3, 4, 5];
        let val = arr[10]; // Buffer overflow!
        "#;
        
        analyzer.analyze_file("test.tetra", test_code);
        let issues = analyzer.get_issues();
        
        // Should find at least one buffer overflow issue
        let buffer_overflow_issues: Vec<&SecurityIssue> = issues.iter()
            .filter(|issue| matches!(issue.issue_type, SecurityIssueType::BufferOverflow))
            .collect();
        
        assert!(!buffer_overflow_issues.is_empty());
    }

    #[test]
    fn test_weak_cryptography_detection() {
        let mut analyzer = StaticAnalyzer::new();
        let test_code = r#"
        let hash = md5("sensitive_data");
        let encrypted = weak_encrypt(data, key);
        "#;
        
        analyzer.analyze_file("test.tetra", test_code);
        let issues = analyzer.get_issues();
        
        // Should find weak cryptography issues
        let crypto_issues: Vec<&SecurityIssue> = issues.iter()
            .filter(|issue| matches!(issue.issue_type, SecurityIssueType::WeakCryptography))
            .collect();
        
        assert!(!crypto_issues.is_empty());
    }

    #[test]
    fn test_hardcoded_key_detection() {
        let mut analyzer = StaticAnalyzer::new();
        let test_code = r#"
        let api_key = "secret123";
        let password = "mypassword";
        "#;
        
        analyzer.analyze_file("test.tetra", test_code);
        let issues = analyzer.get_issues();
        
        // Should find weak key management issues
        let key_issues: Vec<&SecurityIssue> = issues.iter()
            .filter(|issue| matches!(issue.issue_type, SecurityIssueType::WeakKeyManagement))
            .collect();
        
        assert!(!key_issues.is_empty());
    }

    #[test]
    fn test_security_report_generation() {
        let mut analyzer = StaticAnalyzer::new();
        let test_code = r#"
        let arr = [1, 2, 3];
        let val = arr[5]; // Buffer overflow
        let hash = md5("data"); // Weak crypto
        let key = "secret"; // Hardcoded key
        "#;
        
        analyzer.analyze_file("test.tetra", test_code);
        let report = analyzer.generate_security_report();
        
        assert!(!report.is_empty());
        assert!(report.contains("Security Analysis Report"));
        assert!(report.contains("Buffer Overflow"));
        assert!(report.contains("Weak Cryptography"));
        assert!(report.contains("Hardcoded secret or key"));
    }
}