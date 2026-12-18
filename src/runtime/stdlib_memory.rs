//! Standard library functions for 4D memory management
//!
//! These functions provide the runtime interface for Tetra programs
//! to interact with the phase memory manager.

use crate::runtime::memory::{PhaseMemoryManager, PhaseId, MemoryStats};
use std::sync::{Arc, Mutex};

/// Global memory manager instance
static mut MEMORY_MANAGER: Option<PhaseMemoryManager> = None;
static MEMORY_MANAGER_INIT: std::sync::Once = std::sync::Once::new();

/// Initialize the global memory manager
fn init_memory_manager() {
    unsafe {
        MEMORY_MANAGER_INIT.call_once(|| {
            MEMORY_MANAGER = Some(PhaseMemoryManager::new());
        });
    }
}

/// Get reference to the global memory manager
fn get_memory_manager() -> &'static mut PhaseMemoryManager {
    unsafe {
        init_memory_manager();
        MEMORY_MANAGER.as_mut().unwrap()
    }
}

/// Allocate memory in a specific phase's local heap
///
/// # Arguments
/// * `phase` - The phase number to allocate in
/// * `size` - Number of bytes to allocate
///
/// # Returns
/// A pointer to the allocated memory, or an error if allocation fails
pub fn allocate_in_phase(phase: u32, size: usize) -> Result<*mut u8, String> {
    let phase_id = PhaseId::new(phase)?;
    let manager = get_memory_manager();
    let ptr = manager.allocate_in_phase(phase_id, size)?;
    Ok(ptr.as_ptr())
}

/// Create a shared memory region accessible from multiple phases
///
/// # Arguments
/// * `phases` - Vector of phase numbers that can access this region
/// * `size` - Size of the shared region in bytes
///
/// # Returns
/// A handle to the shared memory region
pub fn create_shared_region(phases: Vec<u32>, size: usize) -> Result<SharedMemoryHandle, String> {
    let phase_ids: Result<Vec<PhaseId>, String> = phases
        .into_iter()
        .map(PhaseId::new)
        .collect();
    let phase_ids = phase_ids?;
    
    let manager = get_memory_manager();
    let shared_data = manager.create_shared_region(phase_ids, size)?;
    
    Ok(SharedMemoryHandle {
        data: shared_data,
        size,
    })
}

/// Handle to a shared memory region
#[derive(Debug)]
pub struct SharedMemoryHandle {
    /// The shared data
    pub data: Arc<Mutex<Vec<u8>>>,
    /// Size of the region
    pub size: usize,
}

/// Write data to a shared memory region
pub fn write_to_shared(handle: &SharedMemoryHandle, data: &[u8]) -> Result<(), String> {
    if data.len() > handle.size {
        return Err(format!(
            "Data size {} exceeds shared region size {}",
            data.len(),
            handle.size
        ));
    }
    
    let mut guard = handle.data.lock()
        .map_err(|_| "Failed to lock shared data".to_string())?;
    guard[0..data.len()].copy_from_slice(data);
    Ok(())
}

/// Read data from a shared memory region
pub fn read_from_shared(handle: &SharedMemoryHandle) -> Result<Vec<u8>, String> {
    let guard = handle.data.lock()
        .map_err(|_| "Failed to lock shared data".to_string())?;
    Ok(guard[0..handle.size].to_vec())
}

/// Get memory statistics for a specific phase
pub fn get_phase_stats(phase: u32) -> Result<MemoryStats, String> {
    let phase_id = PhaseId::new(phase)?;
    let manager = get_memory_manager();
    manager.phase_stats(phase_id)
        .ok_or_else(|| format!("No memory manager for phase {}", phase))
}

/// Get overall memory statistics across all phases
pub fn get_overall_stats() -> MemoryStats {
    let manager = get_memory_manager();
    manager.overall_stats()
}
