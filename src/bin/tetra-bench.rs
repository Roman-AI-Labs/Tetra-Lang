//! Tetra Benchmarking Suite
//!
//! Command-line tool for running performance benchmarks on Tetra programs.

use tetra::runtime::profiling::{Profiler, jit, memory, network};
use std::time::Duration;
use std::thread;

fn main() {
    println!("Tetra Performance Benchmarking Suite");
    println!("====================================");
    
    // Create profiler
    let profiler = Profiler::new();
    
    // Run various benchmarks
    benchmark_phase_operations(&profiler);
    benchmark_jit_compilation(&profiler);
    benchmark_memory_optimization(&profiler);
    benchmark_network_performance(&profiler);
    
    // Generate report
    println!("\n{}", profiler.generate_report());
    
    // Identify bottlenecks
    let bottlenecks = profiler.identify_bottlenecks();
    if !bottlenecks.is_empty() {
        println!("Identified Potential Bottlenecks:");
        for bottleneck in bottlenecks {
            println!("  ⚠️  {}", bottleneck);
        }
    } else {
        println!("✅ No significant bottlenecks identified");
    }
}

/// Benchmark phase operations performance
fn benchmark_phase_operations(profiler: &Profiler) {
    println!("\nRunning Phase Operations Benchmark...");
    
    // Simulate phase transition operations
    for i in 0..5 {
        let _guard = profiler.start_timing(&format!("phase_transition_{}", i));
        
        // Simulate work
        thread::sleep(Duration::from_millis(50 + (i * 10)));
        
        // Record phase transition
        profiler.record_phase_transition(&format!("Phase({}) -> Phase({})", i, (i + 1) % 5));
    }
    
    // Simulate function calls in different phases
    for phase in 0..3 {
        for call in 0..10 {
            profiler.record_function_call(&format!("function_{}_in_phase_{}", call, phase));
        }
    }
    
    println!("  Completed phase operations benchmark");
}

/// Benchmark JIT compilation performance
fn benchmark_jit_compilation(profiler: &Profiler) {
    println!("\nRunning JIT Compilation Benchmark...");
    
    let jit = jit::JitCompiler::new();
    
    // Compile functions for different phases
    for phase in 0..5 {
        let _guard = profiler.start_timing(&format!("jit_compile_phase_{}", phase));
        
        match jit.compile_for_phase("compute_intensive_task", phase) {
            Ok(_) => {
                println!("  Compiled function for phase {}", phase);
            }
            Err(e) => {
                eprintln!("  Failed to compile for phase {}: {}", phase, e);
            }
        }
    }
    
    // Show JIT statistics
    let stats = jit.get_statistics();
    println!("  JIT Statistics: {} cached functions, compilation time: {:.2?}", 
             stats.cached_functions, stats.total_compilation_time);
}

/// Benchmark memory optimization performance
fn benchmark_memory_optimization(profiler: &Profiler) {
    println!("\nRunning Memory Optimization Benchmark...");
    
    let optimizer = memory::MemoryOptimizer::new();
    
    // Test vector optimization
    {
        let _guard = profiler.start_timing("memory_vector_optimization");
        
        let mut large_vector: Vec<Vec<i32>> = Vec::new();
        for i in 0..100 {
            let mut inner = Vec::with_capacity(1000);
            for j in 0..100 {
                inner.push(i * j);
            }
            large_vector.push(inner);
        }
        
        let saved_bytes = optimizer.optimize_allocation(&mut large_vector, "large_vector");
        profiler.record_memory_usage("vector_optimization", saved_bytes);
        
        println!("  Optimized vector allocation, saved {} bytes", saved_bytes);
    }
    
    // Test object pooling
    {
        let _guard = profiler.start_timing("object_pooling");
        
        let mut pool: memory::ObjectPool<Vec<i32>> = optimizer.create_object_pool(50);
        
        // Simulate acquiring and releasing objects
        let mut objects = Vec::new();
        for _ in 0..30 {
            objects.push(pool.acquire());
        }
        
        for obj in objects {
            pool.release(obj);
        }
        
        let stats = pool.stats();
        println!("  Object pool stats: {} available, {} created, {:.1}% reuse rate", 
                 stats.available, stats.total_created, stats.reuse_rate * 100.0);
    }
}

/// Benchmark network performance
fn benchmark_network_performance(profiler: &Profiler) {
    println!("\nRunning Network Performance Benchmark...");
    
    let optimizer = network::NetworkOptimizer::new();
    
    // Test data transmission optimization
    {
        let _guard = profiler.start_timing("network_transmission_optimization");
        
        let data = vec![0u8; 1024 * 1024]; // 1MB of data
        let optimized_data = optimizer.optimize_transmission(&data, 50.0); // Target 50 Mbps
        
        println!("  Optimized data transmission: {} -> {} bytes", 
                 data.len(), optimized_data.len());
    }
    
    // Test network performance measurement
    {
        let data_size = 1024 * 1024; // 1MB
        let transfer_time = Duration::from_millis(200); // 200ms transfer time
        
        let metrics = optimizer.measure_performance(data_size, transfer_time);
        let recommendations = optimizer.get_recommendations(&metrics);
        
        println!("  Network metrics: {:.2} MB/s, {:.2}ms latency", 
                 metrics.bytes_sent as f64 / 1_000_000.0 / transfer_time.as_secs_f64(),
                 transfer_time.as_secs_f64() * 1000.0);
                 
        if !recommendations.is_empty() {
            println!("  Network recommendations:");
            for rec in recommendations {
                println!("    • {}", rec);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_benchmark_suite() {
        let profiler = Profiler::new();
        
        // Run a simple benchmark to ensure it works
        {
            let _guard = profiler.start_timing("test_benchmark");
            thread::sleep(Duration::from_millis(10));
        }
        
        let metrics = profiler.get_metrics();
        assert!(metrics.timings.contains_key("test_benchmark"));
    }
}