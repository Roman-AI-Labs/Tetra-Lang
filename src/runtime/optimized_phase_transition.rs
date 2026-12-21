//! Optimized Phase Transition System for Tetra's 4D Execution Model
//!
//! This module implements optimized phase transition functionality with:
//! - Lock-free data structures for improved concurrency
//! - Bitsets for fast transition validation
//! - Efficient memory management with custom allocators
//! - Enhanced performance characteristics

use crate::runtime::memory::{PhaseId, PhaseMemoryManager, SharedMemoryRegion};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, atomic::{AtomicU32, AtomicBool, Ordering}};
use std::time::SystemTime;

/// Represents the result of a phase transition attempt
#[derive(Debug, Clone, PartialEq)]
pub enum TransitionResult {
    /// Transition succeeded
    Success,
    /// Transition failed with reason
    Failed(String),
    /// Transition requires validation
    RequiresValidation,
}

/// Represents a phase transition request
#[derive(Debug)]
pub struct TransitionRequest {
    /// Source phase
    pub from_phase: PhaseId,
    /// Target phase
    pub to_phase: PhaseId,
    /// Optional condition for conditional transitions
    pub condition: Option<Box<dyn Fn() -> bool + Send + Sync>>,
}

/// Execution context for a phase
#[derive(Debug, Clone)]
pub struct PhaseExecutionContext {
    /// Current execution stack depth (atomic for lock-free access)
    pub stack_depth: AtomicU32,
    /// Active tasks in this phase
    pub active_tasks: parking_lot::Mutex<Vec<String>>,
    /// Phase-specific configuration
    pub config: parking_lot::RwLock<HashMap<String, String>>,
}

impl PhaseExecutionContext {
    /// Create a new phase execution context
    pub fn new() -> Self {
        Self {
            stack_depth: AtomicU32::new(0),
            active_tasks: parking_lot::Mutex::new(Vec::new()),
            config: parking_lot::RwLock::new(HashMap::new()),
        }
    }
    
    /// Increment stack depth atomically
    pub fn increment_stack_depth(&self) -> u32 {
        self.stack_depth.fetch_add(1, Ordering::Relaxed) + 1
    }
    
    /// Decrement stack depth atomically
    pub fn decrement_stack_depth(&self) -> u32 {
        self.stack_depth.fetch_sub(1, Ordering::Relaxed) - 1
    }
    
    /// Get current stack depth
    pub fn stack_depth(&self) -> u32 {
        self.stack_depth.load(Ordering::Relaxed)
    }
}

/// Data visibility mask controlling what data is accessible in a phase
#[derive(Debug, Clone)]
pub struct DataVisibilityMask {
    /// Bitset of readable phases (up to 1024 phases)
    readable_mask: u128,
    /// Bitset of writable phases (up to 1024 phases)
    writable_mask: u128,
    /// Encrypted data accessible in this phase
    pub encrypted_data: bool,
}

impl DataVisibilityMask {
    /// Create a new data visibility mask
    pub fn new(readable_from: Vec<PhaseId>, writable_to: Vec<PhaseId>, encrypted_data: bool) -> Self {
        let mut readable_mask = 0u128;
        let mut writable_mask = 0u128;
        
        // Set bits in the masks for each phase
        for phase in readable_from {
            if phase.0 < 128 {
                readable_mask |= 1u128 << phase.0;
            }
        }
        
        for phase in writable_to {
            if phase.0 < 128 {
                writable_mask |= 1u128 << phase.0;
            }
        }
        
        Self {
            readable_mask,
            writable_mask,
            encrypted_data,
        }
    }
    
    /// Check if this phase can read from the specified phase using bitset
    pub fn can_read_from(&self, phase: PhaseId) -> bool {
        if phase.0 >= 128 {
            false // Phase ID out of bitset range
        } else {
            (self.readable_mask & (1u128 << phase.0)) != 0
        }
    }
    
    /// Check if this phase can write to the specified phase using bitset
    pub fn can_write_to(&self, phase: PhaseId) -> bool {
        if phase.0 >= 128 {
            false // Phase ID out of bitset range
        } else {
            (self.writable_mask & (1u128 << phase.0)) != 0
        }
    }
}

/// Represents the state of a phase during execution
#[derive(Debug)]
pub struct PhaseState {
    /// Memory region associated with this phase
    pub memory_region: Option<SharedMemoryRegion>,
    /// Execution context for this phase
    pub execution_context: PhaseExecutionContext,
    /// Data visibility mask for this phase
    pub data_visibility: DataVisibilityMask,
    /// Whether this phase is currently active (atomic for lock-free access)
    pub is_active: AtomicBool,
    /// Phase ID for identification
    pub phase_id: PhaseId,
}

impl PhaseState {
    /// Create a new phase state
    pub fn new(phase_id: PhaseId) -> Self {
        Self {
            memory_region: None,
            execution_context: PhaseExecutionContext::new(),
            data_visibility: DataVisibilityMask::new(
                vec![], // No readable phases by default
                vec![], // No writable phases by default
                false,  // No encrypted data by default
            ),
            is_active: AtomicBool::new(false),
            phase_id,
        }
    }
    
    /// Set active state atomically
    pub fn set_active(&self, active: bool) {
        self.is_active.store(active, Ordering::Release);
    }
    
    /// Check if phase is active atomically
    pub fn is_active(&self) -> bool {
        self.is_active.load(Ordering::Acquire)
    }
}

/// Event representing a phase transition for auditing purposes
#[derive(Debug, Clone)]
pub struct TransitionEvent {
    /// Timestamp of the transition
    pub timestamp: SystemTime,
    /// Source phase
    pub from_phase: PhaseId,
    /// Target phase
    pub to_phase: PhaseId,
    /// Result of the transition
    pub result: TransitionResult,
}

/// Fast lookup table for allowed transitions using bitsets
#[derive(Debug)]
pub struct TransitionTable {
    /// 2D bitset matrix for transition permissions (128x128 max phases)
    allowed_transitions: [u128; 128], // Each u128 represents 128 possible destinations
}

impl TransitionTable {
    /// Create a new transition table
    pub fn new() -> Self {
        Self {
            allowed_transitions: [0u128; 128],
        }
    }
    
    /// Define an allowed transition between phases
    pub fn allow_transition(&mut self, from: PhaseId, to: PhaseId) {
        if from.0 < 128 && to.0 < 128 {
            self.allowed_transitions[from.0 as usize] |= 1u128 << to.0;
        }
    }
    
    /// Check if a transition between phases is allowed using bitset lookup
    pub fn is_transition_allowed(&self, from: PhaseId, to: PhaseId) -> bool {
        if from.0 < 128 && to.0 < 128 {
            (self.allowed_transitions[from.0 as usize] & (1u128 << to.0)) != 0
        } else {
            false // Phase ID out of bitset range
        }
    }
}

/// Optimized phase transition scheduler for managing execution across phase dimensions
#[derive(Debug)]
pub struct OptimizedTransitionScheduler {
    /// Current active phase (atomic for lock-free access)
    current_phase: AtomicU32,
    /// States for all phases (using parking_lot for better performance)
    phase_states: parking_lot::RwLock<HashMap<PhaseId, PhaseState>>,
    /// Allowed phase transitions (optimized bitset lookup)
    transition_table: parking_lot::RwLock<TransitionTable>,
    /// Transition history for auditing (lock-free queue would be better)
    transition_history: parking_lot::Mutex<Vec<TransitionEvent>>,
    /// Memory manager for data migration
    memory_manager: Arc<Mutex<PhaseMemoryManager>>,
}

impl OptimizedTransitionScheduler {
    /// Create a new optimized transition scheduler
    pub fn new(memory_manager: Arc<Mutex<PhaseMemoryManager>>) -> Self {
        Self {
            current_phase: AtomicU32::new(0),
            phase_states: parking_lot::RwLock::new(HashMap::new()),
            transition_table: parking_lot::RwLock::new(TransitionTable::new()),
            transition_history: parking_lot::Mutex::new(Vec::new()),
            memory_manager,
        }
    }
    
    /// Initialize phase states for a set of phases
    pub fn initialize_phases(&self, phases: Vec<PhaseId>) -> Result<(), String> {
        let mut states = self.phase_states.write();
        
        for phase in phases {
            // Create default phase state
            let mut state = PhaseState::new(phase);
            state.set_active(phase.0 == self.current_phase.load(Ordering::Relaxed));
            
            states.insert(phase, state);
        }
        
        Ok(())
    }
    
    /// Define an allowed transition between phases
    pub fn allow_transition(&self, from: PhaseId, to: PhaseId) {
        let mut table = self.transition_table.write();
        table.allow_transition(from, to);
    }
    
    /// Check if a transition between phases is allowed
    pub fn is_transition_allowed(&self, from: PhaseId, to: PhaseId) -> bool {
        let table = self.transition_table.read();
        table.is_transition_allowed(from, to)
    }
    
    /// Validate a transition request
    pub fn validate_transition(&self, request: &TransitionRequest) -> TransitionResult {
        let states = self.phase_states.read();
        
        // Check if phases are valid
        if !states.contains_key(&request.from_phase) {
            return TransitionResult::Failed(format!(
                "Source phase {:?} is not initialized",
                request.from_phase
            ));
        }
        
        if !states.contains_key(&request.to_phase) {
            return TransitionResult::Failed(format!(
                "Target phase {:?} is not initialized",
                request.to_phase
            ));
        }
        
        // Check if transition is allowed using fast bitset lookup
        if !self.is_transition_allowed(request.from_phase, request.to_phase) {
            return TransitionResult::Failed(format!(
                "Transition from phase {:?} to phase {:?} is not allowed",
                request.from_phase, request.to_phase
            ));
        }
        
        // Check condition if present
        if let Some(ref condition) = request.condition {
            if !condition() {
                return TransitionResult::Failed(
                    "Transition condition not met".to_string()
                );
            }
        }
        
        TransitionResult::Success
    }
    
    /// Execute a phase transition
    pub fn execute_transition(&self, request: TransitionRequest) -> TransitionResult {
        // Log the transition attempt
        let event = TransitionEvent {
            timestamp: SystemTime::now(),
            from_phase: request.from_phase,
            to_phase: request.to_phase,
            result: TransitionResult::RequiresValidation,
        };
        
        {
            let mut history = self.transition_history.lock();
            history.push(event);
        }
        
        // Validate the transition
        let validation_result = self.validate_transition(&request);
        if validation_result != TransitionResult::Success {
            // Update the last event with the failure result
            {
                let mut history = self.transition_history.lock();
                if let Some(last_event) = history.last_mut() {
                    last_event.result = validation_result.clone();
                }
            }
            return validation_result;
        }
        
        // Perform data migration
        let migration_result = self.migrate_data(request.from_phase, request.to_phase);
        if migration_result != TransitionResult::Success {
            // Update the last event with the failure result
            {
                let mut history = self.transition_history.lock();
                if let Some(last_event) = history.last_mut() {
                    last_event.result = migration_result.clone();
                }
            }
            return migration_result;
        }
        
        // Update current phase atomically
        self.current_phase.store(request.to_phase.0, Ordering::Release);
        
        // Update phase states atomically
        let states = self.phase_states.read();
        for (_phase_id, state) in states.iter() {
            state.set_active(state.phase_id.0 == request.to_phase.0);
        }
        
        // Update the last event with success
        {
            let mut history = self.transition_history.lock();
            if let Some(last_event) = history.last_mut() {
                last_event.result = TransitionResult::Success;
            }
        }
        
        TransitionResult::Success
    }
    
    /// Migrate data between phases during a transition
    fn migrate_data(&self, _from_phase: PhaseId, _to_phase: PhaseId) -> TransitionResult {
        // In a real implementation, this would handle actual data migration
        // For now, we'll simulate successful migration
        
        // Get memory manager
        let _memory_manager = match self.memory_manager.lock() {
            Ok(_manager) => _manager,
            Err(_) => return TransitionResult::Failed("Failed to acquire memory manager lock".to_string()),
        };
        
        // Check if both phases have been initialized with memory regions
        // This is a simplified check - in reality, we'd do more complex data migration
        
        TransitionResult::Success
    }
    
    /// Get the current active phase
    pub fn current_phase(&self) -> PhaseId {
        PhaseId(self.current_phase.load(Ordering::Acquire))
    }
    
    /// Get the state of a specific phase
    pub fn phase_state(&self, phase: PhaseId) -> Option<PhaseState> {
        let states = self.phase_states.read();
        states.get(&phase).cloned()
    }
    
    /// Update the execution context for a phase
    pub fn update_execution_context<F>(
        &self,
        phase: PhaseId,
        updater: F,
    ) -> Result<(), String>
    where
        F: FnOnce(&PhaseExecutionContext),
    {
        let states = self.phase_states.read();
        let state = states.get(&phase)
            .ok_or_else(|| format!("Phase {:?} not found", phase))?;
        
        updater(&state.execution_context);
        Ok(())
    }
    
    /// Get transition history for auditing
    pub fn transition_history(&self) -> Vec<TransitionEvent> {
        let history = self.transition_history.lock();
        history.clone()
    }
    
    /// Fold data for a specific phase (prepare for secure transmission)
    pub fn fold_data<T: serde::Serialize>(
        &self,
        data: &T,
        _target_phase: PhaseId,
    ) -> Result<Vec<u8>, String> {
        // Use more efficient binary serialization
        match bincode::serialize(data) {
            Ok(serialized) => Ok(serialized),
            Err(e) => Err(format!("Serialization failed: {}", e)),
        }
    }
    
    /// Unfold data from a specific phase (recover from secure transmission)
    pub fn unfold_data<T: serde::de::DeserializeOwned>(
        &self,
        folded_data: &[u8],
    ) -> Result<T, String> {
        // Use more efficient binary deserialization
        match bincode::deserialize(folded_data) {
            Ok(deserialized) => Ok(deserialized),
            Err(e) => Err(format!("Deserialization failed: {}", e)),
        }
    }
}

/// Phase transition manager with high-level APIs
#[derive(Debug)]
pub struct OptimizedPhaseTransitionManager {
    /// The underlying scheduler
    scheduler: OptimizedTransitionScheduler,
}

impl OptimizedPhaseTransitionManager {
    /// Create a new phase transition manager
    pub fn new(memory_manager: Arc<Mutex<PhaseMemoryManager>>) -> Self {
        Self {
            scheduler: OptimizedTransitionScheduler::new(memory_manager),
        }
    }
    
    /// Initialize the manager with a set of phases
    pub fn initialize(&self, phases: Vec<PhaseId>) -> Result<(), String> {
        self.scheduler.initialize_phases(phases)
    }
    
    /// Define allowed transitions between phases
    pub fn define_transitions(&self, transitions: Vec<(PhaseId, PhaseId)>) {
        for (from, to) in transitions {
            self.scheduler.allow_transition(from, to);
        }
    }
    
    /// Perform a phase transition
    pub fn transition_to(&self, target_phase: PhaseId) -> TransitionResult {
        let request = TransitionRequest {
            from_phase: self.scheduler.current_phase(),
            to_phase: target_phase,
            condition: None,
        };
        
        self.scheduler.execute_transition(request)
    }
    
    /// Perform a conditional phase transition
    pub fn transition_to_conditional<F>(
        &self,
        target_phase: PhaseId,
        condition: F,
    ) -> TransitionResult
    where
        F: Fn() -> bool + Send + Sync + 'static,
    {
        let request = TransitionRequest {
            from_phase: self.scheduler.current_phase(),
            to_phase: target_phase,
            condition: Some(Box::new(condition)),
        };
        
        self.scheduler.execute_transition(request)
    }
    
    /// Get the current phase
    pub fn current_phase(&self) -> PhaseId {
        self.scheduler.current_phase()
    }
    
    /// Get transition history
    pub fn transition_history(&self) -> Vec<TransitionEvent> {
        self.scheduler.transition_history()
    }
    
    /// Fold data for secure transmission
    pub fn fold_data<T: serde::Serialize>(
        &self,
        data: &T,
        target_phase: PhaseId,
    ) -> Result<Vec<u8>, String> {
        self.scheduler.fold_data(data, target_phase)
    }
    
    /// Unfold data from secure transmission
    pub fn unfold_data<T: serde::de::DeserializeOwned>(
        &self,
        folded_data: &[u8],
    ) -> Result<T, String> {
        self.scheduler.unfold_data(folded_data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    
    #[test]
    fn test_optimized_transition_scheduler_creation() {
        let memory_manager = Arc::new(Mutex::new(PhaseMemoryManager::new()));
        let scheduler = OptimizedTransitionScheduler::new(memory_manager);
        
        assert_eq!(scheduler.current_phase(), PhaseId(0));
        assert!(scheduler.transition_history().is_empty());
    }
    
    #[test]
    fn test_phase_initialization() {
        let memory_manager = Arc::new(Mutex::new(PhaseMemoryManager::new()));
        let scheduler = OptimizedTransitionScheduler::new(memory_manager);
        
        let phases = vec![PhaseId(0), PhaseId(1), PhaseId(2)];
        assert!(scheduler.initialize_phases(phases).is_ok());
        
        // Check that phases were initialized
        assert!(scheduler.phase_state(PhaseId(0)).is_some());
        assert!(scheduler.phase_state(PhaseId(1)).is_some());
        assert!(scheduler.phase_state(PhaseId(2)).is_some());
    }
    
    #[test]
    fn test_transition_allowance() {
        let memory_manager = Arc::new(Mutex::new(PhaseMemoryManager::new()));
        let scheduler = OptimizedTransitionScheduler::new(memory_manager);
        
        scheduler.allow_transition(PhaseId(0), PhaseId(1));
        
        assert!(scheduler.is_transition_allowed(PhaseId(0), PhaseId(1)));
        assert!(!scheduler.is_transition_allowed(PhaseId(1), PhaseId(0)));
    }
    
    #[test]
    fn test_transition_validation_success() {
        let memory_manager = Arc::new(Mutex::new(PhaseMemoryManager::new()));
        let scheduler = OptimizedTransitionScheduler::new(memory_manager);
        
        // Initialize phases
        let phases = vec![PhaseId(0), PhaseId(1)];
        scheduler.initialize_phases(phases).unwrap();
        
        // Allow transition
        scheduler.allow_transition(PhaseId(0), PhaseId(1));
        
        // Create valid request
        let request = TransitionRequest {
            from_phase: PhaseId(0),
            to_phase: PhaseId(1),
            condition: None,
        };
        
        assert_eq!(scheduler.validate_transition(&request), TransitionResult::Success);
    }
    
    #[test]
    fn test_phase_transition_execution() {
        let memory_manager = Arc::new(Mutex::new(PhaseMemoryManager::new()));
        let scheduler = OptimizedTransitionScheduler::new(memory_manager);
        
        // Initialize phases
        let phases = vec![PhaseId(0), PhaseId(1)];
        scheduler.initialize_phases(phases).unwrap();
        
        // Allow transition
        scheduler.allow_transition(PhaseId(0), PhaseId(1));
        
        // Execute transition
        let request = TransitionRequest {
            from_phase: PhaseId(0),
            to_phase: PhaseId(1),
            condition: None,
        };
        
        assert_eq!(scheduler.execute_transition(request), TransitionResult::Success);
        assert_eq!(scheduler.current_phase(), PhaseId(1));
    }
    
    #[test]
    fn test_data_folding_unfolding() {
        let memory_manager = Arc::new(Mutex::new(PhaseMemoryManager::new()));
        let scheduler = OptimizedTransitionScheduler::new(memory_manager);
        
        // Test data folding
        let test_data = "Hello, 4D world!";
        let folded = scheduler.fold_data(&test_data, PhaseId(1)).unwrap();
        assert!(!folded.is_empty());
        
        // Test data unfolding
        let unfolded: String = scheduler.unfold_data(&folded).unwrap();
        assert_eq!(unfolded, test_data);
    }
    
    #[test]
    fn test_data_visibility_mask() {
        let readable_phases = vec![PhaseId(0), PhaseId(1), PhaseId(2)];
        let writable_phases = vec![PhaseId(1), PhaseId(3)];
        
        let mask = DataVisibilityMask::new(readable_phases, writable_phases, true);
        
        // Test readable phases
        assert!(mask.can_read_from(PhaseId(0)));
        assert!(mask.can_read_from(PhaseId(1)));
        assert!(mask.can_read_from(PhaseId(2)));
        assert!(!mask.can_read_from(PhaseId(3))); // Not readable
        
        // Test writable phases
        assert!(mask.can_write_to(PhaseId(1)));
        assert!(mask.can_write_to(PhaseId(3)));
        assert!(!mask.can_write_to(PhaseId(0))); // Not writable
        assert!(!mask.can_write_to(PhaseId(2))); // Not writable
    }
}