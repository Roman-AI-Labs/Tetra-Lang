//! Simplified Tetra Runtime (tetra_rt)
//!
//! This module implements the core runtime functionality for Tetra's 4D execution model.

use std::collections::HashMap;


/// Identifier for a phase
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PhaseId(pub u32);

/// Represents a range of phases
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhaseRange {
    /// Start phase (inclusive)
    pub start: PhaseId,
    /// End phase (exclusive)
    pub end: PhaseId,
}

impl PhaseRange {
    /// Create a new phase range
    pub fn new(start: PhaseId, end: PhaseId) -> Self {
        Self { start, end }
    }
    
    /// Check if a phase is within this range
    pub fn contains(&self, phase: PhaseId) -> bool {
        phase.0 >= self.start.0 && phase.0 < self.end.0
    }
}

/// Smart type for phase-specific data
#[derive(Debug)]
pub struct PhaseSpecific<T> {
    /// The data
    pub data: T,
    /// The phase this data is specific to
    pub phase: PhaseId,
}

impl<T> PhaseSpecific<T> {
    /// Create new phase-specific data
    pub fn new(data: T, phase: PhaseId) -> Self {
        Self { data, phase }
    }
}

/// Smart type for superposition data
#[derive(Debug)]
pub struct Superposition<T> {
    /// Map of phase to data
    pub data_map: HashMap<PhaseId, T>,
}

impl<T> Superposition<T> {
    /// Create new superposition
    pub fn new() -> Self {
        Self {
            data_map: HashMap::new(),
        }
    }
    
    /// Add data for a specific phase
    pub fn add(&mut self, phase: PhaseId, data: T) {
        self.data_map.insert(phase, data);
    }
    
    /// Get data for a specific phase
    pub fn get(&self, phase: PhaseId) -> Option<&T> {
        self.data_map.get(&phase)
    }
    
    /// Get mutable data for a specific phase
    pub fn get_mut(&mut self, phase: PhaseId) -> Option<&mut T> {
        self.data_map.get_mut(&phase)
    }
    
    /// Remove data for a specific phase
    pub fn remove(&mut self, phase: PhaseId) -> Option<T> {
        self.data_map.remove(&phase)
    }
    
    /// Check if a phase exists in the superposition
    pub fn contains(&self, phase: PhaseId) -> bool {
        self.data_map.contains_key(&phase)
    }
    
    /// Get all phases in the superposition
    pub fn phases(&self) -> Vec<PhaseId> {
        self.data_map.keys().cloned().collect()
    }
}

/// Smart type for folded data
#[derive(Debug, Clone)]
pub struct Folded<T> {
    /// The folded data
    pub data: Vec<u8>,
    /// Phantom data to maintain type information
    pub phantom: std::marker::PhantomData<T>,
}

impl<T> Folded<T> {
    /// Create new folded data
    pub fn new(data: Vec<u8>) -> Self {
        Self {
            data,
            phantom: std::marker::PhantomData,
        }
    }
}

/// Smart type for phase map
#[derive(Debug)]
pub struct PhaseMap<T> {
    /// Map of phase to data
    pub map: HashMap<PhaseId, T>,
}

impl<T> PhaseMap<T> {
    /// Create new phase map
    pub fn new() -> Self {
        Self {
            map: HashMap::new(),
        }
    }
    
    /// Insert data for a phase
    pub fn insert(&mut self, phase: PhaseId, data: T) {
        self.map.insert(phase, data);
    }
    
    /// Get data for a phase
    pub fn get(&self, phase: PhaseId) -> Option<&T> {
        self.map.get(&phase)
    }
    
    /// Get mutable data for a phase
    pub fn get_mut(&mut self, phase: PhaseId) -> Option<&mut T> {
        self.map.get_mut(&phase)
    }
    
    /// Remove data for a phase
    pub fn remove(&mut self, phase: PhaseId) -> Option<T> {
        self.map.remove(&phase)
    }
    
    /// Check if a phase exists in the map
    pub fn contains(&self, phase: PhaseId) -> bool {
        self.map.contains_key(&phase)
    }
    
    /// Get all phases in the map
    pub fn phases(&self) -> Vec<PhaseId> {
        self.map.keys().cloned().collect()
    }
}

/// Get current phase
pub fn current_phase() -> PhaseId {
    PhaseId(0)
}

/// Assert we're in the correct phase
pub fn assert_phase(expected: PhaseId) {
    let current = current_phase();
    assert_eq!(current, expected, "Expected phase {:?}, but currently in phase {:?}", expected, current);
}

/// Jump to a different phase
pub fn jump_phase(_target: PhaseId) -> Result<(), String> {
    // In a real implementation, this would trigger actual phase transition
    Ok(())
}

/// Continue in the current phase
pub fn continue_phase() -> Result<(), String> {
    // This is essentially a no-op in our simplified implementation
    Ok(())
}

/// Create a superposition with labeled branches
pub fn superpose_labeled<T>() -> Superposition<T> {
    Superposition::new()
}

/// Create a simple superposition
pub fn superpose<T>() -> Superposition<T> {
    Superposition::new()
}

// ============================================================================
// Superposition Execution Functions
// ============================================================================

/// Execute a function across multiple phases in parallel
pub fn execute_parallel<F, T>(
    phase_range: PhaseRange,
    func: F,
) -> Result<Superposition<T>, String>
where
    F: Fn(PhaseId) -> T + Send + Sync + Clone + 'static,
    T: Send + Sync + Clone + 'static,
{
    // In a real implementation, this would use the SuperpositionExecutor
    // For this simplified version, we'll execute sequentially
    
    let mut superposition = Superposition::new();
    
    for phase_num in phase_range.start.0..phase_range.end.0 {
        let phase = PhaseId(phase_num);
        let result = func(phase);
        superposition.add(phase, result);
    }
    
    Ok(superposition)
}

/// Execute a labeled superposition with different functions per phase
pub fn execute_labeled<T>(
    phase_functions: Superposition<Box<dyn Fn() -> T + Send + Sync>>,
) -> Result<Superposition<T>, String>
where
    T: Send + Sync + Clone + 'static,
{
    // In a real implementation, this would use the SuperpositionExecutor
    // For this simplified version, we'll execute sequentially
    
    let mut superposition = Superposition::new();
    
    for (phase, func) in phase_functions.data_map {
        let result = func();
        superposition.add(phase, result);
    }
    
    Ok(superposition)
}

/// Collapse a superposition by selecting the fastest result
pub fn collapse_fastest<T: Clone + Send + Sync + 'static>(
    superposition: Superposition<T>,
) -> Option<T> {
    // In a real implementation, this would select based on execution time
    // For this simplified version, we'll just return the first result
    
    superposition.data_map.into_values().next()
}

/// Collapse a superposition by collecting all results
pub fn collapse_all<T: Clone + Send + Sync + 'static>(
    superposition: Superposition<T>,
) -> Vec<T> {
    superposition.data_map.into_values().collect()
}

/// Collapse a superposition by applying a reduction function
pub fn collapse_reduce<T, F, R>(
    superposition: Superposition<T>,
    reducer: F,
) -> R
where
    T: Clone + Send + Sync + 'static,
    F: Fn(Vec<T>) -> R,
{
    let values: Vec<T> = superposition.data_map.into_values().collect();
    reducer(values)
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_phase_range() {
        let range = PhaseRange::new(PhaseId(0), PhaseId(3));
        assert!(range.contains(PhaseId(0)));
        assert!(range.contains(PhaseId(1)));
        assert!(range.contains(PhaseId(2)));
        assert!(!range.contains(PhaseId(3)));
    }
    
    #[test]
    fn test_phase_specific() {
        let data = PhaseSpecific::new("test".to_string(), PhaseId(1));
        assert_eq!(data.phase, PhaseId(1));
        assert_eq!(data.data, "test");
    }
    
    #[test]
    fn test_superposition() {
        let mut superposition = Superposition::new();
        superposition.add(PhaseId(0), "data0".to_string());
        superposition.add(PhaseId(1), "data1".to_string());
        
        assert_eq!(superposition.get(PhaseId(0)), Some(&"data0".to_string()));
        assert_eq!(superposition.get(PhaseId(1)), Some(&"data1".to_string()));
        assert_eq!(superposition.get(PhaseId(2)), None);
        
        // Test mutation
        if let Some(data) = superposition.get_mut(PhaseId(0)) {
            *data = "updated".to_string();
        }
        assert_eq!(superposition.get(PhaseId(0)), Some(&"updated".to_string()));
        
        // Test removal
        assert!(superposition.remove(PhaseId(0)).is_some());
        assert_eq!(superposition.get(PhaseId(0)), None);
        
        // Test contains
        assert!(!superposition.contains(PhaseId(0)));
        assert!(superposition.contains(PhaseId(1)));
        
        // Test phases
        assert_eq!(superposition.phases(), vec![PhaseId(1)]);
    }
    
    #[test]
    fn test_phase_map() {
        let mut map = PhaseMap::new();
        map.insert(PhaseId(0), "value0".to_string());
        map.insert(PhaseId(1), "value1".to_string());
        
        assert_eq!(map.get(PhaseId(0)), Some(&"value0".to_string()));
        assert_eq!(map.get(PhaseId(1)), Some(&"value1".to_string()));
        assert_eq!(map.get(PhaseId(2)), None);
        
        // Test mutation
        if let Some(data) = map.get_mut(PhaseId(0)) {
            *data = "updated".to_string();
        }
        assert_eq!(map.get(PhaseId(0)), Some(&"updated".to_string()));
        
        // Test removal
        assert!(map.remove(PhaseId(0)).is_some());
        assert_eq!(map.get(PhaseId(0)), None);
        
        // Test contains
        assert!(!map.contains(PhaseId(0)));
        assert!(map.contains(PhaseId(1)));
        
        // Test phases
        assert_eq!(map.phases(), vec![PhaseId(1)]);
    }
    
    #[test]
    fn test_runtime_functions() {
        assert_eq!(current_phase(), PhaseId(0));
        assert_phase(PhaseId(0));
        
        // Test jump_phase
        assert!(jump_phase(PhaseId(1)).is_ok());
        
        // Test superpose functions
        let _sup_labeled = superpose_labeled::<String>();
        let _sup = superpose::<String>();
    }
    
    #[test]
    fn test_superposition_execution() {
        // Test execute_parallel
        let range = PhaseRange::new(PhaseId(0), PhaseId(3));
        let superposition = execute_parallel(range, |phase| {
            phase.0 * 2
        }).unwrap();
        
        assert_eq!(superposition.get(PhaseId(0)), Some(&0));
        assert_eq!(superposition.get(PhaseId(1)), Some(&2));
        assert_eq!(superposition.get(PhaseId(2)), Some(&4));
        
        // Test collapse_all
        let all_results = collapse_all(superposition);
        assert_eq!(all_results.len(), 3);
        
        // Test collapse_fastest
        let mut test_superposition = Superposition::new();
        test_superposition.add(PhaseId(0), "first");
        test_superposition.add(PhaseId(1), "second");
        let fastest = collapse_fastest(test_superposition);
        assert!(fastest.is_some());
        
        // Test collapse_reduce
        let mut reduce_superposition = Superposition::new();
        reduce_superposition.add(PhaseId(0), 1);
        reduce_superposition.add(PhaseId(1), 2);
        reduce_superposition.add(PhaseId(2), 3);
        let sum: i32 = collapse_reduce(reduce_superposition, |values| values.iter().sum());
        assert_eq!(sum, 6);
    }
}