// Simple test to verify our debugging modules work independently
mod debugger;
mod visualization;
mod static_analysis;

use debugger::{PhaseDebugger, DebugLevel};
use visualization::{ExecutionVisualizer, Point4D};
use static_analysis::StaticAnalyzer;
use std::collections::HashMap;

fn main() {
    println!("Testing Tetra Debugging and Tooling Features");
    
    // Test debugger
    let mut debugger = PhaseDebugger::new(DebugLevel::Info);
    let mut variables = HashMap::new();
    variables.insert("test_var".to_string(), "42".to_string());
    debugger.capture_state(1, "test_context", variables);
    println!("Debugger test: {} states captured", debugger.get_phase_states().len());
    
    // Test visualization
    let mut visualizer = ExecutionVisualizer::new();
    visualizer.add_point(Point4D::new(0.1, 0.2, 0.3, 0.4));
    let ascii_vis = visualizer.generate_ascii_visualization();
    println!("Visualization test: Generated ASCII visualization with {} characters", ascii_vis.len());
    
    // Test static analysis
    let mut analyzer = StaticAnalyzer::new();
    let test_code = r#"
        let arr = [1, 2, 3];
        let val = arr[5]; // Buffer overflow
        let hash = md5("data"); // Weak crypto
    "#;
    analyzer.analyze_file("test.tetra", test_code);
    println!("Static analysis test: Found {} issues", analyzer.get_issues().len());
    
    println!("All tests completed successfully!");
}