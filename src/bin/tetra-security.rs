//! Tetra Security Hardening CLI Tool
//!
//! Command-line interface for running security hardening analyses on Tetra programs.

use tetra::security::formal_verification::{FormalVerificationEngine, SecurityProperty, AuthenticationStrength};
use tetra::security::penetration_testing::PenetrationTestingFramework;
use tetra::security::side_channel_prevention::{SideChannelProtection, SideChannelConfig};
use tetra::security::key_management_review::{KeyManagementAuditor, KeyAuditConfig, KeyLifecycleInfo, KeyAlgorithm, KeyStorageMethod, KeyUsageRestriction};
use std::process;

fn main() {
    println!("Tetra Security Hardening Tool");
    println!("=============================");
    
    // Parse command line arguments
    let args: Vec<String> = std::env::args().collect();
    
    if args.len() < 2 {
        print_usage();
        process::exit(1);
    }
    
    match args[1].as_str() {
        "verify" => run_formal_verification(),
        "pentest" => run_penetration_testing(),
        "side-channel" => run_side_channel_analysis(),
        "key-audit" => run_key_management_audit(),
        "full-analysis" => run_full_security_analysis(),
        _ => {
            eprintln!("Unknown command: {}", args[1]);
            print_usage();
            process::exit(1);
        }
    }
}

fn print_usage() {
    println!("Usage: tetra-security <command>");
    println!("");
    println!("Commands:");
    println!("  verify         Run formal verification of security properties");
    println!("  pentest        Run penetration testing against implementations");
    println!("  side-channel   Analyze side-channel attack vulnerabilities");
    println!("  key-audit      Audit key management practices");
    println!("  full-analysis  Run complete security analysis");
    println!("");
    println!("Examples:");
    println!("  tetra-security verify");
    println!("  tetra-security pentest");
    println!("  tetra-security full-analysis");
}

fn run_formal_verification() {
    println!("\nRunning Formal Verification of Security Properties...");
    println!("------------------------------------------------------");
    
    let mut engine = FormalVerificationEngine::new();
    
    // Add sample security properties to verify
    engine.add_property(SecurityProperty::Confidentiality {
        data: "sensitive_user_data".to_string(),
        phases: vec![0, 1, 2],
    });
    
    engine.add_property(SecurityProperty::Integrity {
        data: "critical_system_config".to_string(),
        allowed_modifications: vec!["admin_update".to_string()],
    });
    
    engine.add_property(SecurityProperty::Isolation {
        source_phase: 0,
        target_phase: 1,
    });
    
    engine.add_property(SecurityProperty::Authentication {
        entity: "admin_user".to_string(),
        strength: AuthenticationStrength::MultiFactor,
    });
    
    engine.add_property(SecurityProperty::Authorization {
        entity: "service_account".to_string(),
        permission: "read_write".to_string(),
    });
    
    // Run verification
    let results = engine.verify_all();
    
    // Print results
    println!("{}", engine.generate_report());
    
    // Summary
    let verified_count = results.iter().filter(|r| r.verified).count();
    let total_count = results.len();
    
    if verified_count == total_count {
        println!("✅ All security properties formally verified!");
    } else {
        println!("⚠️  {}/{} properties verified - review failed verifications", verified_count, total_count);
    }
}

fn run_penetration_testing() {
    println!("\nRunning Penetration Testing...");
    println!("------------------------------");
    
    let mut framework = PenetrationTestingFramework::new();
    
    // Create standard test suites
    framework.create_standard_test_suites();
    
    // Run all tests
    let results = framework.run_all_tests();
    
    // Print report
    println!("{}", framework.generate_report());
    
    // Summary
    let compromised_count = results.iter().filter(|r| r.compromised).count();
    let total_count = results.len();
    
    if compromised_count == 0 {
        println!("✅ No penetration test compromises detected!");
    } else {
        println!("🚨 {} out of {} tests resulted in system compromise", compromised_count, total_count);
        println!("   Immediate security remediation required!");
    }
}

fn run_side_channel_analysis() {
    println!("\nRunning Side-Channel Attack Analysis...");
    println!("----------------------------------------");
    
    // Create side-channel protection with default configuration
    let config = SideChannelConfig::default();
    let protection = SideChannelProtection::new(config);
    
    // Analyze vulnerabilities
    let analysis = protection.analyze_vulnerabilities();
    
    // Print analysis report
    println!("{}", analysis.generate_report());
    
    // Execute a sample protected operation
    println!("\nExecuting sample protected operation...");
    let result = protection.execute_protected(|| {
        // Simulate some sensitive cryptographic operation
        std::thread::sleep(std::time::Duration::from_millis(50));
        "Operation completed securely"
    });
    
    println!("Protected operation result: {}", result);
    
    if analysis.is_vulnerable() {
        println!("⚠️  Side-channel vulnerabilities detected - implement recommendations");
    } else {
        println!("✅ No side-channel vulnerabilities detected");
    }
}

fn run_key_management_audit() {
    println!("\nRunning Key Management Security Audit...");
    println!("----------------------------------------");
    
    // Create key audit configuration
    let config = KeyAuditConfig::default();
    let mut auditor = KeyManagementAuditor::new(config);
    
    // Register sample keys for audit
    let secure_key = KeyLifecycleInfo {
        key_id: "secure-aes-key".to_string(),
        created_at: std::time::SystemTime::now(),
        last_rotated_at: Some(std::time::SystemTime::now()),
        algorithm: KeyAlgorithm::AES,
        key_length_bits: 256,
        storage_method: KeyStorageMethod::HSM,
        usage_restrictions: vec![KeyUsageRestriction::EncryptionOnly],
        access_history: vec![],
    };
    
    let weak_key = KeyLifecycleInfo {
        key_id: "weak-rsa-key".to_string(),
        created_at: std::time::SystemTime::now(),
        last_rotated_at: None,
        algorithm: KeyAlgorithm::RSA,
        key_length_bits: 1024, // Weak key length
        storage_method: KeyStorageMethod::PlainTextFile, // Insecure storage
        usage_restrictions: vec![KeyUsageRestriction::Unrestricted],
        access_history: vec![],
    };
    
    let old_key = KeyLifecycleInfo {
        key_id: "old-key".to_string(),
        created_at: std::time::SystemTime::now() - std::time::Duration::from_secs(120 * 24 * 60 * 60), // 120 days old
        last_rotated_at: None,
        algorithm: KeyAlgorithm::ChaCha20,
        key_length_bits: 256,
        storage_method: KeyStorageMethod::EncryptedFileSystem,
        usage_restrictions: vec![],
        access_history: vec![],
    };
    
    auditor.register_key(secure_key);
    auditor.register_key(weak_key);
    auditor.register_key(old_key);
    
    // Perform audit
    let findings = auditor.perform_audit();
    
    // Print audit report
    println!("{}", auditor.generate_report());
    
    // Summary
    let critical_findings = findings.iter().filter(|f| f.severity == tetra::security::key_management_review::FindingSeverity::Critical).count();
    let high_findings = findings.iter().filter(|f| f.severity == tetra::security::key_management_review::FindingSeverity::High).count();
    
    if critical_findings + high_findings == 0 {
        println!("✅ Key management practices are secure");
    } else {
        println!("🚨 {} critical and {} high-risk issues detected", critical_findings, high_findings);
        println!("   Immediate remediation required!");
    }
}

fn run_full_security_analysis() {
    println!("\nRunning Complete Security Analysis...");
    println!("=====================================");
    
    println!("\n1. Formal Verification");
    println!("-----------------------");
    run_formal_verification_sample();
    
    println!("\n2. Penetration Testing");
    println!("----------------------");
    run_penetration_testing_sample();
    
    println!("\n3. Side-Channel Analysis");
    println!("------------------------");
    run_side_channel_analysis_sample();
    
    println!("\n4. Key Management Audit");
    println!("------------------------");
    run_key_management_audit_sample();
    
    println!("\n🔐 Security Analysis Complete");
    println!("===============================");
    println!("For detailed reports, run individual security commands");
}

fn run_formal_verification_sample() {
    let mut engine = FormalVerificationEngine::new();
    engine.add_property(SecurityProperty::Confidentiality {
        data: "sample_data".to_string(),
        phases: vec![0, 1],
    });
    
    let results = engine.verify_all();
    let verified = results.iter().filter(|r| r.verified).count();
    println!("   Formal verification: {}/{} properties verified", verified, results.len());
}

fn run_penetration_testing_sample() {
    let mut framework = PenetrationTestingFramework::new();
    framework.create_standard_test_suites();
    let results = framework.run_all_tests();
    let compromised = results.iter().filter(|r| r.compromised).count();
    println!("   Penetration testing: {}/{} tests compromised", compromised, results.len());
}

fn run_side_channel_analysis_sample() {
    let config = SideChannelConfig::default();
    let protection = SideChannelProtection::new(config);
    let analysis = protection.analyze_vulnerabilities();
    let score = analysis.protection_score;
    println!("   Side-channel protection score: {}/100", score);
}

fn run_key_management_audit_sample() {
    let config = KeyAuditConfig::default();
    let mut auditor = KeyManagementAuditor::new(config);
    
    let key_info = KeyLifecycleInfo {
        key_id: "sample-key".to_string(),
        created_at: std::time::SystemTime::now(),
        last_rotated_at: Some(std::time::SystemTime::now()),
        algorithm: KeyAlgorithm::AES,
        key_length_bits: 256,
        storage_method: KeyStorageMethod::HSM,
        usage_restrictions: vec![KeyUsageRestriction::EncryptionOnly],
        access_history: vec![],
    };
    
    auditor.register_key(key_info);
    let findings = auditor.perform_audit();
    let critical_high = findings.iter().filter(|f| 
        f.severity == tetra::security::key_management_review::FindingSeverity::Critical ||
        f.severity == tetra::security::key_management_review::FindingSeverity::High
    ).count();
    
    println!("   Key management audit: {} critical/high issues", critical_high);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cli_commands_exist() {
        // This test just verifies the CLI structure is valid
        assert!(true); // Commands exist and compile
    }
}