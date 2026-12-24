//! Tests for the 4D Memory Model Implementation

#[cfg(test)]
mod tests {
    use super::super::memory::*;
    use std::sync::{Arc, Mutex};
    use std::thread;

    #[test]
    fn test_phase_heap_basic_allocation() {
        let mut heap = PhaseHeap::new(PhaseId(0), 1024);
        
        // Allocate small chunks
        let ptr1 = heap.allocate(100).expect("First allocation should succeed");
        let ptr2 = heap.allocate(200).expect("Second allocation should succeed");
        
        // Pointers should be non-null
        assert!(!ptr1.as_ptr().is_null());
        assert!(!ptr2.as_ptr().is_null());
        
        // Check stats
        let stats = heap.stats();
        assert_eq!(stats.total_allocated, 300);
        assert_eq!(stats.allocation_count, 2);
    }

    #[test]
    fn test_phase_heap_out_of_memory() {
        let mut heap = PhaseHeap::new(PhaseId(0), 100);
        
        // Allocate almost all memory
        let _ptr1 = heap.allocate(90).expect("First allocation should succeed");
        
        // Try to allocate too much
        let result = heap.allocate(20);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("Out of memory"));
    }

    #[test]
    fn test_phase_memory_manager_allocation() {
        let mut manager = PhaseMemoryManager::new();
        
        // Allocate in different phases
        let ptr1 = manager.allocate_in_phase(PhaseId(0), 100)
            .expect("Phase 0 allocation should succeed");
        let ptr2 = manager.allocate_in_phase(PhaseId(1), 200)
            .expect("Phase 1 allocation should succeed");
            
        assert!(!ptr1.as_ptr().is_null());
        assert!(!ptr2.as_ptr().is_null());
        
        // Check overall stats
        let stats = manager.overall_stats();
        assert_eq!(stats.allocation_count, 2);
        assert_eq!(stats.total_allocated, 300);
    }

    #[test]
    fn test_shared_memory_region() {
        let mut manager = PhaseMemoryManager::new();
        let phases = vec![PhaseId(0), PhaseId(1), PhaseId(2)];
        
        // Create shared region
        let shared_data = manager.create_shared_region(phases.clone(), 1024)
            .expect("Shared region creation should succeed");
            
        // Write data
        {
            let mut data = shared_data.lock().unwrap();
            data[0..5].copy_from_slice(b"hello");
            data[5..12].copy_from_slice(b" world!");
        }
        
        // Read data back
        {
            let data = shared_data.lock().unwrap();
            assert_eq!(&data[0..12], b"hello world!");
        }
        
        // Verify shared region is stored
        assert!(manager.get_shared_region(0).is_some());
        let region = manager.get_shared_region(0).unwrap();
        assert_eq!(region.accessible_from, phases);
        assert_eq!(region.size, 1024);
    }

    #[test]
    fn test_inter_phase_pointer() {
        let data = Arc::new(Mutex::new(vec![0; 1024]));
        let phases = vec![PhaseId(0), PhaseId(1)];
        
        let pointer = InterPhasePointer::new(data.clone(), 0, 100, phases.clone());
        
        // Test accessibility
        assert!(pointer.accessible_from(PhaseId(0)));
        assert!(pointer.accessible_from(PhaseId(1)));
        assert!(!pointer.accessible_from(PhaseId(2)));
        
        // Test writing and reading
        pointer.write(b"Hello, 4D memory!").expect("Write should succeed");
        let read_data = pointer.data().expect("Read should succeed");
        assert_eq!(&read_data[0..17], b"Hello, 4D memory!");
    }

    #[test]
    fn test_phase_id_validation() {
        // Valid phase IDs
        assert!(PhaseId::new(0).is_ok());
        assert!(PhaseId::new(1023).is_ok());
        
        // Invalid phase ID
        assert!(PhaseId::new(1024).is_err());
        assert!(PhaseId::new(1024).unwrap_err().contains("exceeds maximum"));
    }

    #[test]
    fn test_thread_safety_of_shared_regions() {
        let mut manager = PhaseMemoryManager::new();
        let phases = vec![PhaseId(0), PhaseId(1)];
        
        // Create shared region
        let shared_data = manager.create_shared_region(phases, 1024)
            .expect("Shared region creation should succeed");
            
        // Clone the Arc for use in threads
        let shared_data_clone1 = shared_data.clone();
        let shared_data_clone2 = shared_data.clone();
        
        // Spawn two threads that write to the shared region
        let handle1 = thread::spawn(move || {
            let mut data = shared_data_clone1.lock().unwrap();
            data[0..19].copy_from_slice(b"Thread 1 wrote this");
        });
        
        let handle2 = thread::spawn(move || {
            let mut data = shared_data_clone2.lock().unwrap();
            data[20..39].copy_from_slice(b"Thread 2 wrote this");
        });
        
        // Wait for threads to complete
        handle1.join().unwrap();
        handle2.join().unwrap();
        
        // Verify data was written by both threads
        let data = shared_data.lock().unwrap();
        assert_eq!(&data[0..19], b"Thread 1 wrote this");
        assert_eq!(&data[20..39], b"Thread 2 wrote this");
    }
}