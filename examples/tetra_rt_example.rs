//! Example demonstrating the Tetra Runtime functionality

use tetra::runtime::tetra_rt::*;

fn main() {
    println!("Tetra Runtime Example");
    
    // Demonstrate PhaseId and PhaseRange
    let phase_0 = PhaseId(0);
    let phase_1 = PhaseId(1);
    let phase_range = PhaseRange::new(phase_0, PhaseId(3));
    
    println!("Phase 0: {:?}", phase_0);
    println!("Phase 1: {:?}", phase_1);
    println!("Phase range contains Phase 0: {}", phase_range.contains(phase_0));
    println!("Phase range contains Phase 1: {}", phase_range.contains(phase_1));
    
    // Demonstrate smart types
    let phase_specific = PhaseSpecific::new("Hello from Phase 0", phase_0);
    println!("Phase-specific data: {} in phase {:?}", 
             phase_specific.data, phase_specific.phase);
    
    // Demonstrate superposition
    let mut superposition = superpose::<String>();
    superposition.add(phase_0, "Data for Phase 0".to_string());
    superposition.add(phase_1, "Data for Phase 1".to_string());
    
    if let Some(data) = superposition.get(phase_0) {
        println!("Superposition data for Phase 0: {}", data);
    }
    
    // Demonstrate phase map
    let mut phase_map = PhaseMap::new();
    phase_map.insert(phase_0, "Value in Phase 0".to_string());
    phase_map.insert(phase_1, "Value in Phase 1".to_string());
    
    if let Some(value) = phase_map.get(phase_0) {
        println!("Phase map value for Phase 0: {}", value);
    }
    
    // Demonstrate runtime functions
    println!("Current phase: {:?}", current_phase());
    assert_phase(PhaseId(0));
    println!("Asserted we're in Phase 0");
    
    // Jump to a different phase
    jump_phase(PhaseId(1)).unwrap();
    println!("Jumped to Phase 1");
    
    // Create labeled superposition
    let labeled_superposition = superpose_labeled::<i32>();
    println!("Created labeled superposition");
    
    println!("Example completed successfully!");
}