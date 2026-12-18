//! Tetra Debugging Tool
//!
//! Command-line interface for debugging Tetra programs with phase state inspection,
//! 4D execution visualization, and security analysis.

use tetra::debugger::{PhaseDebugger, DebugLevel, DebugSession};
use tetra::visualization::{ExecutionVisualizer, TimelineVisualizer, EventType};
use tetra::static_analysis::StaticAnalyzer;
use tetra::runtime::profiling::Profiler;
use std::collections::HashMap;
use std::fs;
use std::io::{self, Write};

/// Main entry point for the Tetra debugging tool
fn main() {
    println!("Tetra Debugging and Tooling Suite");
    println!("==================================");
    
    // Parse command line arguments
    let args: Vec<String> = std::env::args().collect();
    
    if args.len() < 2 {
        show_help();
        return;
    }
    
    let command = &args[1];
    
    match command.as_str() {
        "debug" => {
            if args.len() < 3 {
                eprintln!("Error: debug command requires a file argument");
                return;
            }
            debug_phase_states(&args[2]);
        }
        "visualize" => {
            if args.len() < 3 {
                eprintln!("Error: visualize command requires a file argument");
                return;
            }
            visualize_execution(&args[2]);
        }
        "analyze" => {
            if args.len() < 3 {
                eprintln!("Error: analyze command requires a file argument");
                return;
            }
            analyze_security(&args[2]);
        }
        "profile" => {
            profile_operations();
        }
        "help" | "--help" | "-h" => {
            show_help();
        }
        _ => {
            eprintln!("Unknown command: {}", command);
            show_help();
        }
    }
}

/// Show help information
fn show_help() {
    println!("Usage: tetra-debug <command> [options]");
    println!();
    println!("Commands:");
    println!("  debug <file>     Debug phase states in a Tetra program");
    println!("  visualize <file> Visualize 4D execution of a Tetra program");
    println!("  analyze <file>   Analyze security issues in a Tetra program");
    println!("  profile          Profile phase operations");
    println!("  help             Show this help message");
    println!();
    println!("Examples:");
    println!("  tetra-debug debug example.tetra");
    println!("  tetra-debug visualize example.tetra");
    println!("  tetra-debug analyze example.tetra");
}

/// Debug phase states in a Tetra program
fn debug_phase_states(filepath: &str) {
    println!("Debugging phase states in: {}", filepath);
    
    // Create a debugger
    let mut debugger = PhaseDebugger::new(DebugLevel::Verbose);
    
    // Set some breakpoints for demonstration
    debugger.set_breakpoint(1, "main");
    debugger.set_breakpoint(2, "process_data");
    
    // Simulate capturing some phase states
    let mut variables1 = HashMap::new();
    variables1.insert("x".to_string(), "42".to_string());
    variables1.insert("phase_counter".to_string(), "1".to_string());
    
    let mut variables2 = HashMap::new();
    variables2.insert("data".to_string(), "[1, 2, 3]".to_string());
    variables2.insert("processed".to_string(), "true".to_string());
    
    debugger.capture_state(1, "main", variables1);
    debugger.capture_state(2, "process_data", variables2);
    
    // Create a debug session
    let mut session = DebugSession::new(debugger);
    
    println!("\nDebug Session Started");
    println!("Press Enter to step through states, or 'q' to quit");
    
    let mut input = String::new();
    loop {
        print!("> ");
        io::stdout().flush().unwrap();
        
        input.clear();
        io::stdin().read_line(&mut input).unwrap();
        
        let input = input.trim();
        if input == "q" || input == "quit" {
            break;
        }
        
        match session.step() {
            Some(state) => {
                println!("State: Phase {} @ {}", state.id, state.context);
                for (name, value) in &state.variables {
                    println!("  {}: {}", name, value);
                }
            }
            None => {
                println!("End of debug session");
                break;
            }
        }
    }
    
    // Print summary
    session.get_debugger().print_summary();
}

/// Visualize 4D execution of a Tetra program
fn visualize_execution(filepath: &str) {
    println!("Visualizing 4D execution of: {}", filepath);
    
    // Create visualizers
    let mut visualizer = ExecutionVisualizer::new();
    let mut timeline = TimelineVisualizer::new();
    
    // Simulate some execution data
    visualizer.add_point(tetra::visualization::Point4D::new(0.1, 0.2, 0.3, 0.0));
    visualizer.add_point(tetra::visualization::Point4D::new(0.4, 0.5, 0.6, 1.0));
    visualizer.add_point(tetra::visualization::Point4D::new(0.7, 0.8, 0.9, 2.0));
    
    visualizer.add_transition(0, 1, "initialize_data");
    visualizer.add_transition(1, 2, "process_data");
    
    visualizer.add_superposition(
        vec![1, 2], 
        vec![0.7, 0.3]
    );
    
    // Add timeline events
    timeline.add_event(EventType::PhaseTransition, "Start execution", Some(0));
    timeline.add_event(EventType::FunctionCall, "main()", None);
    timeline.add_event(EventType::SuperpositionCreation, "Create superposition", Some(1));
    timeline.add_event(EventType::DataFolding, "Fold data across phases", Some(2));
    timeline.add_event(EventType::PhaseTransition, "Process complete", Some(3));
    
    // Generate visualizations
    println!("\nASCII Visualization:");
    println!("{}", visualizer.generate_ascii_visualization());
    
    println!("Timeline Visualization:");
    println!("{}", timeline.generate_timeline());
    
    // Generate SVG (in a real implementation, this would be saved to a file)
    println!("SVG Visualization (first 500 characters):");
    let svg = visualizer.generate_svg_visualization();
    println!("{}", &svg[..svg.len().min(500)]);
    
    if svg.len() > 500 {
        println!("... (truncated)");
    }
    
    // Export JSON data
    println!("\nJSON Export:");
    let json = visualizer.export_json();
    println!("{}", &json[..json.len().min(300)]);
    if json.len() > 300 {
        println!("... (truncated)");
    }
}

/// Analyze security issues in a Tetra program
fn analyze_security(filepath: &str) {
    println!("Analyzing security issues in: {}", filepath);
    
    // Try to read the file
    let content = match fs::read_to_string(filepath) {
        Ok(content) => content,
        Err(e) => {
            eprintln!("Error reading file {}: {}", filepath, e);
            return;
        }
    };
    
    // Create analyzer
    let mut analyzer = StaticAnalyzer::new();
    
    // Analyze the file
    analyzer.analyze_file(filepath, &content);
    
    // Generate and print report
    let report = analyzer.generate_security_report();
    println!("{}", report);
    
    // Show issue counts
    let issue_counts = analyzer.get_issue_counts();
    if !issue_counts.is_empty() {
        println!("\nIssue Counts by Type:");
        for (issue_type, count) in issue_counts {
            println!("  {}: {}", issue_type, count);
        }
    }
}

/// Profile phase operations
fn profile_operations() {
    println!("Profiling phase operations...");
    
    // Create profiler
    let profiler = Profiler::new();
    
    // Simulate some operations
    {
        let _guard = profiler.start_timing("phase_transition_0_to_1");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    
    {
        let _guard = profiler.start_timing("superposition_creation");
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    
    {
        let _guard = profiler.start_timing("data_folding");
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    
    profiler.record_memory_usage("phase_0", 1024);
    profiler.record_memory_usage("phase_1", 2048);
    profiler.record_phase_transition("0->1");
    profiler.record_function_call("process_data");
    
    // Generate report
    let report = profiler.generate_report();
    println!("{}", report);
    
    // Identify bottlenecks
    let bottlenecks = profiler.identify_bottlenecks();
    if !bottlenecks.is_empty() {
        println!("Identified Bottlenecks:");
        for bottleneck in bottlenecks {
            println!("  - {}", bottleneck);
        }
    } else {
        println!("No significant bottlenecks identified.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_help_display() {
        // This test just ensures the help function doesn't panic
        show_help();
        // If we get here, the function ran without panicking
        assert!(true);
    }
}