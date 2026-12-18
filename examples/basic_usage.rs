//! Basic usage example for Tetra's new standard library components

use tetra::runtime::{
    PhaseId,
    PhaseRange,
    PhaseMap,
    Superposition,
    tetra_rt,
};
use tetra::runtime::geometric_algebra::{Multivector4D, Vector4D, GAOperations, PhaseGeometricOps};
use tetra::runtime::utilities::{TimeUtils, DataUtils};

fn main() {
    println!("Tetra Basic Usage Example");
    println!("=========================");
    
    // Example 1: Phase operations using tetra_rt utilities
    let phase_a = PhaseId(5);
    let phase_b = PhaseId(3);
    println!("Phase arithmetic: {:?}, {:?}", phase_a, phase_b);
    let mut superposition = Superposition::new();
    superposition.add(phase_a, "data_a");
    superposition.add(phase_b, "data_b");
    println!("Superposition has {} phases", superposition.phases().len());
    
    // Example 2: 4D Geometric Algebra
    let vector_a = Multivector4D::from_vector(1.0, 0.0, 0.0, 0.0);
    let vector_b = Multivector4D::from_vector(0.0, 1.0, 0.0, 0.0);
    let wedge_product = GAOperations::wedge(&vector_a, &vector_b);
    println!("Geometric algebra wedge product computed");
    
    // Example 3: 4D Vector operations
    let vec4d = Vector4D::new(1.0, 2.0, 3.0, 4.0);
    let normalized = vec4d.normalize();
    println!("4D vector normalization: magnitude = {:.3}", normalized.magnitude());
    
    // Example 4: Utility functions
    let data = vec![1, 2, 3, 4, 5];
    let serialized = DataUtils::serialize(&data).unwrap();
    let deserialized = DataUtils::deserialize::<Vec<i32>>(&serialized).unwrap();
    println!("Data serialization roundtrip: {:?} -> {:?}", data, deserialized);
    
    println!("\nAll basic usage examples completed successfully!");
}