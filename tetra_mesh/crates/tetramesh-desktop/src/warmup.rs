//! Desktop TetraKernel warmup + honest timing label.
//!
//! Runs the fixed allowlisted TetraKernel warmup calls (arena/ring) and a
//! 1 MiB batch transform timing before/after warmup. The label is explicit
//! that this is a local warmup/transform timing, never a guaranteed OS-wide
//! speedup.

use std::time::Instant;

/// Human-readable honesty label for a measured before/after ratio.
pub fn warmup_ratio_label(speedup: f64) -> &'static str {
    if !speedup.is_finite() || (speedup - 1.0).abs() < 0.05 {
        "baseline"
    } else if speedup < 1.0 {
        "slower run — not a speedup"
    } else {
        "local transform timing only"
    }
}

/// Run the desktop TetraKernel warmup + 1 MiB transform timing.
///
/// Preserves the kill-switch and software fallback behavior. Every field in
/// the result is a measured value or an explicit availability state.
pub fn desktop_boost_benchmark() -> serde_json::Value {
    if tetramesh_runtime::is_tetrakernel_disabled() {
        return serde_json::json!({
            "status": "disabled",
            "summary": "Warmup skipped — TetraKernel kill-switch active (Rust fallback remains active)",
            "label": "disabled"
        });
    }
    let Some(kernel) = tetramesh_runtime::TetraKernel::load_optional() else {
        return serde_json::json!({
            "status": "fallback",
            "summary": "Warmup skipped — TetraKernel not loaded (pure Rust fallback active)",
            "label": "fallback"
        });
    };

    let mut before_buf = vec![0x5Au8; 1024 * 1024];
    let before_start = Instant::now();
    let before_ok = kernel
        .batch_xor_transform(&mut before_buf, 0x9e37_79b9_7f4a_7c15)
        .is_ok();
    let before_ms = before_start.elapsed().as_secs_f64() * 1000.0;

    let warm_start = Instant::now();
    let _ = kernel.arena_fini(42);
    let arena_ok = kernel.arena_init(42, 64 * 1024).is_ok();
    let ring_ok = kernel
        .create_ring("tetramesh_laptop_boost", 64 * 1024, 4096, 0)
        .is_ok();
    let warmup_ms = warm_start.elapsed().as_secs_f64() * 1000.0;

    let mut after_buf = vec![0xA5u8; 1024 * 1024];
    let after_start = Instant::now();
    let after_ok = kernel
        .batch_xor_transform(&mut after_buf, 0x9e37_79b9_7f4a_7c15)
        .is_ok();
    let after_ms = after_start.elapsed().as_secs_f64() * 1000.0;
    let speedup = if after_ms > 0.0 {
        before_ms / after_ms
    } else {
        0.0
    };
    let label = warmup_ratio_label(speedup);
    let summary = format!(
        "Warmup: {:.2}x ({}) · 1 MiB transform {:.2} ms → {:.2} ms · TetraKernel {}",
        speedup,
        label,
        before_ms,
        after_ms,
        kernel.version()
    );
    serde_json::json!({
        "status": if before_ok && after_ok { "warmed" } else { "partial" },
        "label": label,
        "kernel_version": kernel.version(),
        "library_path": kernel.library_path().display().to_string(),
        "warmup_ms": warmup_ms,
        "before_ms": before_ms,
        "after_ms": after_ms,
        "speedup": speedup,
        "arena": arena_ok,
        "ring": ring_ok,
        "benchmark": "local TetraKernel warmup + 1 MiB transform timing (not an OS-wide speedup claim)",
        "summary": summary
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_honest_about_baseline_and_slower_runs() {
        assert_eq!(warmup_ratio_label(1.0), "baseline");
        assert_eq!(warmup_ratio_label(1.02), "baseline");
        assert!(warmup_ratio_label(0.8).contains("not a speedup"));
        assert!(warmup_ratio_label(1.5).contains("local transform"));
    }

    #[test]
    fn warmup_result_has_measured_fields_or_explicit_skip() {
        let v = desktop_boost_benchmark();
        let status = v.get("status").and_then(|s| s.as_str()).unwrap_or("");
        assert!(matches!(status, "warmed" | "partial" | "disabled" | "fallback"));
        assert!(v.get("summary").and_then(|s| s.as_str()).is_some());
        if matches!(status, "warmed" | "partial") {
            assert!(v.get("before_ms").and_then(|n| n.as_f64()).is_some());
            assert!(v.get("after_ms").and_then(|n| n.as_f64()).is_some());
            assert!(v.get("speedup").and_then(|n| n.as_f64()).is_some());
        }
    }
}
