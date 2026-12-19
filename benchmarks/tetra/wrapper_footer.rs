
fn main() {
    println!("---JSON-START---");
    println!("[");
    
    let warmup_iters: u64 = if std::env::var("QUICK").is_ok() { 1 } else { 5 };
    let timed_iters: u64 = if std::env::var("QUICK").is_ok() { 2 } else { 20 };
    
    for _ in 0..warmup_iters {
        main_fn();
    }
    
    let start = Instant::now();
    for _ in 0..timed_iters {
        main_fn();
    }
    let elapsed = start.elapsed();
    let total_time = elapsed.as_secs_f64();
    let throughput = timed_iters as f64 / total_time;
    
    println!("  {{\"name\": \"tetra_combined\", \"throughput\": {:.2}, \"unit\": \"ops/s\"}}", throughput);
    println!("]");
    println!("---JSON-END---");
}
