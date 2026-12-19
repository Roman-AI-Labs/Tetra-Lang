//! Minimal compiling stub for memory stdlib (benchmark path only).
//! Full implementation is in src/runtime/memory.rs.
use crate::runtime::memory::{PhaseMemoryManager, PhaseId, MemoryStats};
use std::sync::{Arc, Mutex};

static mut MEMORY_MANAGER: Option<PhaseMemoryManager> = None;
static MEMORY_MANAGER_INIT: std::sync::Once = std::sync::Once::new();

fn init_memory_manager() {
    unsafe {
        MEMORY_MANAGER_INIT.call_once(|| {
            MEMORY_MANAGER = Some(PhaseMemoryManager::new());
        });
    }
}

#[allow(static_mut_refs)]
fn get_memory_manager() -> &'static mut PhaseMemoryManager {
    unsafe {
        init_memory_manager();
        MEMORY_MANAGER.as_mut().unwrap()
    }
}

pub fn allocate_in_phase(phase: u32, size: usize) -> Result<*mut u8, String> {
    let phase_id = PhaseId::new(phase)?;
    let manager = get_memory_manager();
    let ptr = manager.allocate_in_phase(phase_id, size)?;
    Ok(ptr.as_ptr())
}

#[derive(Debug)]
pub struct SharedMemoryHandle {
    pub data: Arc<Mutex<Vec<u8>>>,
    pub size: usize,
}

pub fn create_shared_region(phases: Vec<u32>, size: usize) -> Result<SharedMemoryHandle, String> {
    let phase_ids: Result<Vec<PhaseId>, String> = phases.into_iter().map(PhaseId::new).collect();
    let _ = phase_ids?;
    Ok(SharedMemoryHandle { data: Arc::new(Mutex::new(vec![0; size])), size })
}
pub fn write_to_shared(_h: &SharedMemoryHandle, _d: &[u8]) -> Result<(), String> { Ok(()) }
pub fn read_from_shared(h: &SharedMemoryHandle) -> Result<Vec<u8>, String> { Ok(vec![0; h.size]) }
pub fn get_phase_stats(_p: u32) -> Result<MemoryStats, String> { Ok(MemoryStats { total_allocated: 0, allocation_count: 0, peak_usage: 0 }) }
pub fn get_overall_stats() -> MemoryStats { MemoryStats { total_allocated: 0, allocation_count: 0, peak_usage: 0 } }

