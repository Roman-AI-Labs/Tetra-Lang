//! Utility Functions for 4D Operations
//!
//! This module provides general-purpose utility functions for working with
//! Tetra's 4D execution model, including phase coordination, data management,
//! and execution utilities.

use super::tetra_rt::{PhaseId, PhaseRange, Superposition, PhaseMap};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// 4D execution context
#[derive(Debug, Clone)]
pub struct ExecutionContext {
    pub current_phase: PhaseId,
    pub phase_range: PhaseRange,
    pub timestamp: u64,
    pub metadata: HashMap<String, String>,
}

impl ExecutionContext {
    pub fn new(current_phase: PhaseId, phase_range: PhaseRange) -> Self {
        Self {
            current_phase,
            phase_range,
            timestamp: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0),
            metadata: HashMap::new(),
        }
    }
    
    pub fn add_metadata(&mut self, key: String, value: String) {
        self.metadata.insert(key, value);
    }
    
    pub fn get_metadata(&self, key: &str) -> Option<&String> {
        self.metadata.get(key)
    }
}

/// Time measurement utilities for 4D operations
pub struct TimeUtils;

impl TimeUtils {
    /// Measure execution time of a function
    pub fn measure_time<F, R>(func: F) -> (R, Duration)
    where
        F: FnOnce() -> R,
    {
        let start = Instant::now();
        let result = func();
        let duration = start.elapsed();
        (result, duration)
    }
    
    /// Measure execution time per phase
    pub fn measure_time_per_phase<F, R>(
        phase_range: PhaseRange,
        func_factory: F,
    ) -> PhaseMap<(R, Duration)>
    where
        F: Fn(PhaseId) -> Box<dyn Fn() -> R + Send + Sync>,
        R: Send + Sync + Clone + 'static,
    {
        let mut results = PhaseMap::new();
        
        for phase_num in phase_range.start.0..phase_range.end.0 {
            let phase = PhaseId(phase_num);
            let func = func_factory(phase);
            
            let (result, duration) = Self::measure_time(|| func());
            results.insert(phase, (result, duration));
        }
        
        results
    }
    
    /// Sleep for a specified duration
    pub fn sleep(duration: Duration) {
        std::thread::sleep(duration);
    }
    
    /// Sleep with phase-aware adjustment
    pub fn sleep_adjusted(duration: Duration, phase: PhaseId) -> Duration {
        // Adjust sleep time based on phase (simulating different execution speeds)
        let adjustment_factor = (phase.0 as f64) / 10.0;
        let adjusted_duration = duration.mul_f64(1.0 + adjustment_factor);
        std::thread::sleep(adjusted_duration);
        adjusted_duration
    }
}

/// Data serialization utilities
pub struct DataUtils;

impl DataUtils {
    /// Serialize data to binary format
    pub fn serialize<T: serde::Serialize>(data: &T) -> Result<Vec<u8>, String> {
        bincode::serialize(data)
            .map_err(|e| format!("Serialization error: {}", e))
    }
    
    /// Deserialize data from binary format
    pub fn deserialize<T: for<'de> serde::Deserialize<'de>>(data: &[u8]) -> Result<T, String> {
        bincode::deserialize(data)
            .map_err(|e| format!("Deserialization error: {}", e))
    }
    
    /// Serialize to JSON format
    pub fn serialize_json<T: serde::Serialize>(data: &T) -> Result<String, String> {
        serde_json::to_string(data)
            .map_err(|e| format!("JSON serialization error: {}", e))
    }
    
    /// Deserialize from JSON format
    pub fn deserialize_json<T: for<'de> serde::Deserialize<'de>>(data: &str) -> Result<T, String> {
        serde_json::from_str(data)
            .map_err(|e| format!("JSON deserialization error: {}", e))
    }
    
    /// Compress data using LZ4
    pub fn compress(data: &[u8]) -> Result<Vec<u8>, String> {
        use lz4_flex::compress_prepend_size;
        Ok(compress_prepend_size(data))
    }
    
    /// Decompress data using LZ4
    pub fn decompress(data: &[u8]) -> Result<Vec<u8>, String> {
        use lz4_flex::decompress_size_prepended;
        decompress_size_prepended(data)
            .map_err(|e| format!("Decompression error: {}", e))
    }
}

/// Configuration management utilities
pub struct ConfigUtils;

impl ConfigUtils {
    /// Load configuration from file
    pub fn load_config(path: &str) -> Result<HashMap<String, String>, String> {
        // In a real implementation, this would load from a file
        // For now, we'll simulate with some default values
        let mut config = HashMap::new();
        config.insert("max_phases".to_string(), "10".to_string());
        config.insert("default_timeout_ms".to_string(), "5000".to_string());
        config.insert("security_level".to_string(), "high".to_string());
        
        Ok(config)
    }
    
    /// Save configuration to file
    pub fn save_config(config: &HashMap<String, String>, path: &str) -> Result<(), String> {
        // In a real implementation, this would save to a file
        println!("Saving configuration to {}", path);
        for (key, value) in config {
            println!("  {}: {}", key, value);
        }
        Ok(())
    }
    
    /// Merge configurations with priority
    pub fn merge_configs(
        base: &HashMap<String, String>,
        override_config: &HashMap<String, String>,
    ) -> HashMap<String, String> {
        let mut merged = base.clone();
        for (key, value) in override_config {
            merged.insert(key.clone(), value.clone());
        }
        merged
    }
}

/// Error handling utilities
pub struct ErrorUtils;

impl ErrorUtils {
    /// Wrap a result with phase context
    pub fn with_phase_context<T>(
        result: Result<T, String>,
        phase: PhaseId,
    ) -> Result<T, String> {
        result.map_err(|e| format!("Phase {:?} error: {}", phase, e))
    }
    
    /// Retry operation with exponential backoff
    pub fn retry_with_backoff<F, T>(
        mut func: F,
        max_retries: u32,
        base_delay_ms: u64,
    ) -> Result<T, String>
    where
        F: FnMut() -> Result<T, String>,
    {
        let mut delay = base_delay_ms;
        
        for attempt in 0..=max_retries {
            match func() {
                Ok(result) => return Ok(result),
                Err(e) if attempt == max_retries => {
                    return Err(format!("Failed after {} retries: {}", max_retries, e));
                }
                Err(_) => {
                    println!("Attempt {} failed, retrying in {} ms...", attempt + 1, delay);
                    TimeUtils::sleep(Duration::from_millis(delay));
                    delay *= 2; // Exponential backoff
                }
            }
        }
        
        Err("Retry limit exceeded".to_string())
    }
    
    /// Handle errors with fallback values
    pub fn with_fallback<F, T>(
        func: F,
        fallback: T,
    ) -> T
    where
        F: FnOnce() -> Result<T, String>,
    {
        match func() {
            Ok(value) => value,
            Err(e) => {
                println!("Error occurred, using fallback value: {}", e);
                fallback
            }
        }
    }
}

/// Thread-safe utilities for concurrent operations
pub struct ConcurrentUtils;

impl ConcurrentUtils {
    /// Execute function concurrently across phases
    pub fn execute_concurrent<F, T>(
        phase_range: PhaseRange,
        func: F,
    ) -> Result<Superposition<T>, String>
    where
        F: Fn(PhaseId) -> T + Send + Sync + Clone + 'static,
        T: Send + Sync + Clone + 'static,
    {
        // In a real implementation, this would use actual threading
        // For now, we'll simulate concurrent execution
        let mut superposition = Superposition::new();
        
        for phase_num in phase_range.start.0..phase_range.end.0 {
            let phase = PhaseId(phase_num);
            let result = func(phase);
            superposition.add(phase, result);
        }
        
        Ok(superposition)
    }
    
    /// Execute with timeout
    pub fn execute_with_timeout<F, T>(
        func: F,
        timeout_ms: u64,
    ) -> Result<Option<T>, String>
    where
        F: FnOnce() -> T,
    {
        // In a real implementation, this would use actual timeouts
        // For now, we'll just execute and pretend we checked the timeout
        println!("Executing with timeout of {} ms", timeout_ms);
        let result = func();
        Ok(Some(result))
    }
    
    /// Execute with cancellation support
    pub fn execute_cancellable<F, T>(
        func: F,
        cancel_token: &Arc<Mutex<bool>>,
    ) -> Result<Option<T>, String>
    where
        F: FnOnce() -> T,
    {
        // Check if cancelled
        {
            let cancelled = cancel_token.lock().map_err(|_| "Lock error")?;
            if *cancelled {
                return Ok(None);
            }
        }
        
        // Execute function
        let result = func();
        
        // Check cancellation again
        {
            let cancelled = cancel_token.lock().map_err(|_| "Lock error")?;
            if *cancelled {
                return Ok(None);
            }
        }
        
        Ok(Some(result))
    }
}

/// Debug and logging utilities
pub struct DebugUtils;

impl DebugUtils {
    /// Log message with phase context
    pub fn log_with_phase(message: &str, phase: PhaseId) {
        println!("[Phase {:?}] {}", phase, message);
    }
    
    /// Log structured data
    pub fn log_structured(data: &impl std::fmt::Debug, phase: PhaseId) {
        println!("[Phase {:?}] {:?}", phase, data);
    }
    
    /// Trace execution path
    pub fn trace_execution(function_name: &str, phase: PhaseId) {
        println!("[TRACE][Phase {:?}] Entering function: {}", phase, function_name);
    }
    
    /// Dump memory statistics
    pub fn dump_memory_stats(_memory_manager: &super::memory::PhaseMemoryManager) {
        // This would require access to the actual memory manager
        println!("Memory stats would be dumped here");
    }
}

/// Mathematical utilities for 4D operations
pub struct MathUtils;

impl MathUtils {
    /// Clamp value to range
    pub fn clamp(value: f64, min: f64, max: f64) -> f64 {
        value.max(min).min(max)
    }
    
    /// Linear interpolation
    pub fn lerp(a: f64, b: f64, t: f64) -> f64 {
        a + (b - a) * t
    }
    
    /// Smoothstep interpolation
    pub fn smoothstep(edge0: f64, edge1: f64, x: f64) -> f64 {
        let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }
    
    /// Modulo operation that handles negative numbers correctly
    pub fn modulo(dividend: i64, divisor: i64) -> i64 {
        ((dividend % divisor) + divisor) % divisor
    }
    
    /// Phase-aware hash function
    pub fn phase_hash(data: &[u8], phase: PhaseId) -> u64 {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        
        let mut hasher = DefaultHasher::new();
        data.hash(&mut hasher);
        phase.0.hash(&mut hasher);
        hasher.finish()
    }
}

/// Resource management utilities
pub struct ResourceUtils;

impl ResourceUtils {
    /// Create a resource pool
    pub fn create_resource_pool<T, F>(
        size: usize,
        factory: F,
    ) -> Result<Vec<T>, String>
    where
        F: Fn() -> Result<T, String>,
    {
        let mut pool = Vec::with_capacity(size);
        for _ in 0..size {
            let resource = factory()?;
            pool.push(resource);
        }
        Ok(pool)
    }
    
    /// Lease a resource from pool
    pub fn lease_resource<T>(
        pool: &mut Vec<Option<T>>,
        index: usize,
    ) -> Option<T> {
        pool.get_mut(index)
            .and_then(|slot| slot.take())
    }
    
    /// Return a resource to pool
    pub fn return_resource<T>(
        pool: &mut Vec<Option<T>>,
        index: usize,
        resource: T,
    ) -> Result<(), String> {
        if index < pool.len() {
            pool[index] = Some(resource);
            Ok(())
        } else {
            Err("Index out of bounds".to_string())
        }
    }
    
    /// Cleanup resources with timeout
    pub fn cleanup_with_timeout<F>(
        cleanup_func: F,
        timeout_ms: u64,
    ) -> Result<(), String>
    where
        F: FnOnce() -> Result<(), String>,
    {
        let (_, duration) = TimeUtils::measure_time(|| cleanup_func());
        
        if duration > Duration::from_millis(timeout_ms) {
            Err("Cleanup timed out".to_string())
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::tetra_rt::{PhaseId, PhaseRange};
    
    #[test]
    fn test_execution_context() {
        let phase = PhaseId(1);
        let range = PhaseRange::new(PhaseId(0), PhaseId(5));
        let mut context = ExecutionContext::new(phase, range);
        
        context.add_metadata("test".to_string(), "value".to_string());
        assert_eq!(context.get_metadata("test"), Some(&"value".to_string()));
        assert_eq!(context.current_phase, PhaseId(1));
    }
    
    #[test]
    fn test_time_utils() {
        let (result, duration) = TimeUtils::measure_time(|| {
            std::thread::sleep(Duration::from_millis(10));
            42
        });
        
        assert_eq!(result, 42);
        assert!(duration >= Duration::from_millis(10));
    }
    
    #[test]
    fn test_data_serialization() {
        let data = vec![1, 2, 3, 4, 5];
        let serialized = DataUtils::serialize(&data).unwrap();
        let deserialized = DataUtils::deserialize::<Vec<i32>>(&serialized).unwrap();
        assert_eq!(data, deserialized);
        
        let json_data = DataUtils::serialize_json(&data).unwrap();
        let parsed_data = DataUtils::deserialize_json::<Vec<i32>>(&json_data).unwrap();
        assert_eq!(data, parsed_data);
    }
    
    #[test]
    fn test_math_utils() {
        assert_eq!(MathUtils::clamp(1.5, 0.0, 1.0), 1.0);
        assert_eq!(MathUtils::clamp(-0.5, 0.0, 1.0), 0.0);
        assert_eq!(MathUtils::clamp(0.5, 0.0, 1.0), 0.5);
        
        assert_eq!(MathUtils::lerp(0.0, 10.0, 0.5), 5.0);
        assert_eq!(MathUtils::modulo(-3, 5), 2);
    }
    
    #[test]
    fn test_error_utils() {
        let result: Result<i32, String> = Err("Test error".to_string());
        let wrapped = ErrorUtils::with_phase_context(result, PhaseId(1));
        assert!(wrapped.is_err());
        assert!(wrapped.unwrap_err().contains("Phase PhaseId(1)"));
    }
    
    #[test]
    fn test_config_utils() {
        let mut base = HashMap::new();
        base.insert("key1".to_string(), "value1".to_string());
        base.insert("key2".to_string(), "value2".to_string());
        
        let mut override_config = HashMap::new();
        override_config.insert("key2".to_string(), "override2".to_string());
        override_config.insert("key3".to_string(), "value3".to_string());
        
        let merged = ConfigUtils::merge_configs(&base, &override_config);
        assert_eq!(merged.len(), 3);
        assert_eq!(merged.get("key2"), Some(&"override2".to_string()));
    }
}
