//! 4D Memory Model Implementation
//!
//! This module implements the core memory management system for Tetra's 4D execution model.
//! It provides:
//! - Phase memory manager for allocating and managing memory across phases
//! - Shared memory regions accessible from multiple phases
//! - Phase-local heap allocation
//! - Inter-phase pointer handling

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::ptr::NonNull;

/// Unique identifier for a memory region
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MemoryRegionId(pub u64);

/// Identifier for a phase
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PhaseId(pub u32);

impl PhaseId {
    /// Maximum valid phase number
    pub const MAX_PHASE: u32 = 1023;
    
    /// Create a new PhaseId, validating it's within bounds
    pub fn new(id: u32) -> Result<Self, String> {
        if id > Self::MAX_PHASE {
            Err(format!("Phase ID {} exceeds maximum {}", id, Self::MAX_PHASE))
        } else {
            Ok(PhaseId(id))
        }
    }
}

/// Represents a region of memory allocated in a specific phase
#[derive(Debug)]
pub struct MemoryRegion {
    /// The raw memory buffer
    pub data: Vec<u8>,
    /// The phase this region belongs to
    pub phase_id: PhaseId,
    /// Size of the allocated region
    pub size: usize,
    /// Offset within the phase's heap
    pub offset: usize,
}

/// Represents a shared memory region accessible from multiple phases
#[derive(Debug, Clone)]
pub struct SharedMemoryRegion {
    /// The shared data, protected by a mutex for thread safety
    pub data: Arc<Mutex<Vec<u8>>>,
    /// Phases that can access this region
    pub accessible_from: Vec<PhaseId>,
    /// Size of the shared region
    pub size: usize,
}

/// Statistics about memory usage in a phase
#[derive(Debug, Clone)]
pub struct MemoryStats {
    /// Total allocated bytes
    pub total_allocated: usize,
    /// Number of active allocations
    pub allocation_count: usize,
    /// Peak memory usage
    pub peak_usage: usize,
}

/// Phase-local heap allocator
#[derive(Debug)]
pub struct PhaseHeap {
    /// The underlying memory buffer
    buffer: Vec<u8>,
    /// Current allocation offset
    offset: usize,
    /// Allocation metadata for tracking
    allocations: HashMap<usize, usize>, // offset -> size
    /// Peak memory usage observed
    peak_usage: usize,
    /// Associated phase ID
    phase_id: PhaseId,
    /// Maximum heap size
    max_size: usize,
}

impl PhaseHeap {
    /// Create a new phase heap with the specified maximum size
    pub fn new(phase_id: PhaseId, max_size: usize) -> Self {
        Self {
            buffer: vec![0; max_size],
            offset: 0,
            allocations: HashMap::new(),
            peak_usage: 0,
            phase_id,
            max_size,
        }
    }
    
    /// Allocate memory within this phase's heap
    pub fn allocate(&mut self, size: usize) -> Result<NonNull<u8>, String> {
        if self.offset + size > self.max_size {
            return Err(format!(
                "Out of memory in phase {}: requested {} bytes, {} available",
                self.phase_id.0,
                size,
                self.max_size - self.offset
            ));
        }
        
        let ptr = unsafe {
            NonNull::new(self.buffer.as_mut_ptr().add(self.offset))
                .ok_or("Failed to create pointer")?
        };
        
        self.allocations.insert(self.offset, size);
        self.offset += size;
        
        // Update peak usage
        if self.offset > self.peak_usage {
            self.peak_usage = self.offset;
        }
        
        Ok(ptr)
    }
    
    /// Get statistics about this heap's usage
    pub fn stats(&self) -> MemoryStats {
        MemoryStats {
            total_allocated: self.offset,
            allocation_count: self.allocations.len(),
            peak_usage: self.peak_usage,
        }
    }
    
    /// Get the phase ID this heap belongs to
    pub fn phase_id(&self) -> PhaseId {
        self.phase_id
    }
}

/// Manages memory across all phases in the 4D execution model
#[derive(Debug)]
pub struct PhaseMemoryManager {
    /// Per-phase memory regions
    phase_heaps: HashMap<PhaseId, PhaseHeap>,
    /// Shared memory regions accessible from multiple phases
    shared_regions: Vec<SharedMemoryRegion>,
    /// Next ID for memory regions
    next_region_id: u64,
    /// Default heap size per phase
    default_heap_size: usize,
}

impl PhaseMemoryManager {
    /// Create a new phase memory manager with default settings
    pub fn new() -> Self {
        Self {
            phase_heaps: HashMap::new(),
            shared_regions: Vec::new(),
            next_region_id: 0,
            default_heap_size: 1024 * 1024, // 1MB default heap size
        }
    }
    
    /// Create a new phase memory manager with custom heap size
    pub fn with_heap_size(default_heap_size: usize) -> Self {
        Self {
            phase_heaps: HashMap::new(),
            shared_regions: Vec::new(),
            next_region_id: 0,
            default_heap_size,
        }
    }
    
    /// Ensure a phase heap exists for the given phase
    fn ensure_phase_heap(&mut self, phase_id: PhaseId) -> Result<(), String> {
        if !self.phase_heaps.contains_key(&phase_id) {
            let heap = PhaseHeap::new(phase_id, self.default_heap_size);
            self.phase_heaps.insert(phase_id, heap);
        }
        Ok(())
    }
    
    /// Allocate memory in a specific phase's local heap
    pub fn allocate_in_phase(&mut self, phase_id: PhaseId, size: usize) -> Result<NonNull<u8>, String> {
        self.ensure_phase_heap(phase_id)?;
        
        let heap = self.phase_heaps.get_mut(&phase_id)
            .ok_or("Failed to get phase heap")?;
            
        heap.allocate(size)
    }
    
    /// Create a shared memory region accessible from multiple phases
    pub fn create_shared_region(
        &mut self,
        accessible_phases: Vec<PhaseId>,
        size: usize,
    ) -> Result<Arc<Mutex<Vec<u8>>>, String> {
        // Validate that all phases are valid
        for phase in &accessible_phases {
            self.ensure_phase_heap(*phase)?;
        }
        
        let data = Arc::new(Mutex::new(vec![0; size]));
        let shared_region = SharedMemoryRegion {
            data: data.clone(),
            accessible_from: accessible_phases,
            size,
        };
        
        self.shared_regions.push(shared_region);
        Ok(data)
    }
    
    /// Get a reference to an existing shared memory region
    pub fn get_shared_region(&self, index: usize) -> Option<&SharedMemoryRegion> {
        self.shared_regions.get(index)
    }
    
    /// Get statistics for a specific phase's memory usage
    pub fn phase_stats(&self, phase_id: PhaseId) -> Option<MemoryStats> {
        self.phase_heaps.get(&phase_id).map(|heap| heap.stats())
    }
    
    /// Get overall memory statistics across all phases
    pub fn overall_stats(&self) -> MemoryStats {
        let mut total_allocated = 0;
        let mut allocation_count = 0;
        let mut peak_usage = 0;
        
        for heap in self.phase_heaps.values() {
            let stats = heap.stats();
            total_allocated += stats.total_allocated;
            allocation_count += stats.allocation_count;
            peak_usage += stats.peak_usage;
        }
        
        MemoryStats {
            total_allocated,
            allocation_count,
            peak_usage,
        }
    }
}

impl Default for PhaseMemoryManager {
    fn default() -> Self {
        Self::new()
    }
}

/// Handle for memory allocated in a specific phase
#[derive(Debug)]
pub struct PhasePointer {
    /// Raw pointer to the memory
    ptr: NonNull<u8>,
    /// Phase where this memory was allocated
    phase_id: PhaseId,
    /// Size of the allocated memory
    size: usize,
}

impl PhasePointer {
    /// Create a new phase pointer
    pub fn new(ptr: NonNull<u8>, phase_id: PhaseId, size: usize) -> Self {
        Self { ptr, phase_id, size }
    }
    
    /// Get the raw pointer
    pub fn as_ptr(&self) -> *mut u8 {
        self.ptr.as_ptr()
    }
    
    /// Get the phase ID where this memory was allocated
    pub fn phase_id(&self) -> PhaseId {
        self.phase_id
    }
    
    /// Get the size of the allocated memory
    pub fn size(&self) -> usize {
        self.size
    }
}

/// Inter-phase pointer that can reference data across phase boundaries
#[derive(Debug)]
pub struct InterPhasePointer {
    /// The actual data, potentially shared across phases
    data: Arc<Mutex<Vec<u8>>>,
    /// Offset within the shared data
    offset: usize,
    /// Size of the data segment
    size: usize,
    /// Phases that can access this data
    accessible_phases: Vec<PhaseId>,
}

impl InterPhasePointer {
    /// Create a new inter-phase pointer
    pub fn new(
        data: Arc<Mutex<Vec<u8>>>,
        offset: usize,
        size: usize,
        accessible_phases: Vec<PhaseId>,
    ) -> Self {
        Self {
            data,
            offset,
            size,
            accessible_phases,
        }
    }
    
    /// Check if this pointer can be accessed from the given phase
    pub fn accessible_from(&self, phase_id: PhaseId) -> bool {
        self.accessible_phases.contains(&phase_id)
    }
    
    /// Get the data as a slice (locking the mutex)
    pub fn data(&self) -> Result<Vec<u8>, String> {
        let guard = self.data.lock()
            .map_err(|_| "Failed to lock shared data".to_string())?;
        Ok(guard[self.offset..self.offset + self.size].to_vec())
    }
    
    /// Write data to this pointer (locking the mutex)
    pub fn write(&self, src: &[u8]) -> Result<(), String> {
        if src.len() > self.size {
            return Err(format!(
                "Data too large for segment: capacity {}, got {}",
                self.size,
                src.len()
            ));
        }
        
        let mut guard = self.data.lock()
            .map_err(|_| "Failed to lock shared data".to_string())?;
        
        let end = self.offset + self.size;
        if end > guard.len() {
            return Err("Shared region bounds exceed backing storage".to_string());
        }
        guard[self.offset..self.offset + src.len()].copy_from_slice(src);
        if src.len() < self.size {
            for byte in &mut guard[self.offset + src.len()..end] {
                *byte = 0;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_phase_heap_allocation() {
        let mut heap = PhaseHeap::new(PhaseId(0), 1024);
        
        // Allocate small chunk
        let ptr1 = heap.allocate(100).expect("Allocation should succeed");
        assert!(!ptr1.as_ptr().is_null());
        
        // Allocate another chunk
        let ptr2 = heap.allocate(200).expect("Allocation should succeed");
        assert!(!ptr2.as_ptr().is_null());
        
        // Check stats
        let stats = heap.stats();
        assert_eq!(stats.total_allocated, 300);
        assert_eq!(stats.allocation_count, 2);
    }
    
    #[test]
    fn test_phase_memory_manager() {
        let mut manager = PhaseMemoryManager::new();
        
        // Allocate in phase 0
        let ptr = manager.allocate_in_phase(PhaseId(0), 100)
            .expect("Allocation should succeed");
        assert!(!ptr.as_ptr().is_null());
        
        // Allocate in phase 1
        let ptr = manager.allocate_in_phase(PhaseId(1), 200)
            .expect("Allocation should succeed");
        assert!(!ptr.as_ptr().is_null());
        
        // Check stats
        let stats = manager.overall_stats();
        assert_eq!(stats.allocation_count, 2);
    }
    
    #[test]
    fn test_shared_region() {
        let mut manager = PhaseMemoryManager::new();
        let phases = vec![PhaseId(0), PhaseId(1)];
        
        let shared_data = manager.create_shared_region(phases.clone(), 1024)
            .expect("Shared region creation should succeed");
        
        // Write to shared data
        {
            let mut data = shared_data.lock().unwrap();
            data[0..5].copy_from_slice(b"hello");
        }
        
        // Verify data can be read
        {
            let data = shared_data.lock().unwrap();
            assert_eq!(&data[0..5], b"hello");
        }
        
        // Check that the shared region is stored
        assert!(manager.get_shared_region(0).is_some());
    }
    
    #[test]
    fn test_inter_phase_pointer() {
        let data = Arc::new(Mutex::new(vec![0; 1024]));
        let phases = vec![PhaseId(0), PhaseId(1)];
        
        let pointer = InterPhasePointer::new(data.clone(), 0, 16, phases.clone());
        
        // Should be accessible from both phases
        assert!(pointer.accessible_from(PhaseId(0)));
        assert!(pointer.accessible_from(PhaseId(1)));
        assert!(!pointer.accessible_from(PhaseId(2)));
        
        // Write and read data - make sure size matches
        pointer.write(b"Hello, 4D world!").expect("Write should succeed");
        let read_data = pointer.data().expect("Read should succeed");
        assert_eq!(&read_data[0..16], b"Hello, 4D world!");
    }
}