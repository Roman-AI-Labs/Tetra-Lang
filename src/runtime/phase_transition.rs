//! Phase Transition System for Tetra's 4D Execution Model
//!
//! This module implements the core phase transition functionality, including:
//! - Transition scheduling and execution
//! - State management during phase changes
//! - Data migration between phases
//! - Transition validation and safety checks

use crate::runtime::memory::{PhaseId, PhaseMemoryManager, SharedMemoryRegion};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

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
pub struct TransitionRequest {
    /// Source phase
    pub from_phase: PhaseId,
    /// Target phase
    pub to_phase: PhaseId,
    /// Optional condition description for conditional transitions
    pub condition_description: Option<String>,
}

// Manual Debug implementation to avoid issues with function traits
impl std::fmt::Debug for TransitionRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TransitionRequest")
            .field("from_phase", &self.from_phase)
            .field("to_phase", &self.to_phase)
            .field("condition_description", &self.condition_description)
            .finish()
    }
}

/// Represents the state of a phase during execution
#[derive(Debug, Clone)]
pub struct PhaseState {
    /// Memory region associated with this phase
    pub memory_region: Option<SharedMemoryRegion>,
    /// Execution context for this phase
    pub execution_context: PhaseExecutionContext,
    /// Data visibility mask for this phase
    pub data_visibility: DataVisibilityMask,
    /// Whether this phase is currently active
    pub is_active: bool,
}

/// Execution context for a phase
#[derive(Debug, Clone)]
pub struct PhaseExecutionContext {
    /// Current execution stack depth
    pub stack_depth: usize,
    /// Active tasks in this phase
    pub active_tasks: Vec<String>,
    /// Phase-specific configuration
    pub config: HashMap<String, String>,
}

/// Data visibility mask controlling what data is accessible in a phase
#[derive(Debug, Clone)]
pub struct DataVisibilityMask {
    /// Phases this phase can read from
    pub readable_from: Vec<PhaseId>,
    /// Phases this phase can write to
    pub writable_to: Vec<PhaseId>,
    /// Encrypted data accessible in this phase
    pub encrypted_data: bool,
}

impl DataVisibilityMask {
    /// Create a new data visibility mask
    pub fn new(readable_from: Vec<PhaseId>, writable_to: Vec<PhaseId>, encrypted_data: bool) -> Self {
        Self {
            readable_from,
            writable_to,
            encrypted_data,
        }
    }
    
    /// Check if this phase can read from the specified phase
    pub fn can_read_from(&self, phase: PhaseId) -> bool {
        self.readable_from.contains(&phase)
    }
    
    /// Check if this phase can write to the specified phase
    pub fn can_write_to(&self, phase: PhaseId) -> bool {
        self.writable_to.contains(&phase)
    }
}

/// Phase transition scheduler for managing execution across phase dimensions
#[derive(Debug)]
pub struct TransitionScheduler {
    /// Current active phase
    current_phase: PhaseId,
    /// States for all phases
    phase_states: HashMap<PhaseId, PhaseState>,
    /// Allowed phase transitions
    allowed_transitions: HashMap<(PhaseId, PhaseId), bool>,
    /// Transition history for auditing
    transition_history: Vec<TransitionEvent>,
    /// Memory manager for data migration
    memory_manager: Arc<Mutex<PhaseMemoryManager>>,
}

/// Event representing a phase transition for auditing purposes
#[derive(Debug, Clone)]
pub struct TransitionEvent {
    /// Timestamp of the transition
    pub timestamp: std::time::SystemTime,
    /// Source phase
    pub from_phase: PhaseId,
    /// Target phase
    pub to_phase: PhaseId,
    /// Result of the transition
    pub result: TransitionResult,
}

impl TransitionScheduler {
    /// Create a new transition scheduler
    pub fn new(memory_manager: Arc<Mutex<PhaseMemoryManager>>) -> Self {
        Self {
            current_phase: PhaseId(0),
            phase_states: HashMap::new(),
            allowed_transitions: HashMap::new(),
            transition_history: Vec::new(),
            memory_manager,
        }
    }
    
    /// Initialize phase states for a set of phases
    pub fn initialize_phases(&mut self, phases: Vec<PhaseId>) -> Result<(), String> {
        for phase in phases {
            // Create default phase state
            let state = PhaseState {
                memory_region: None,
                execution_context: PhaseExecutionContext {
                    stack_depth: 0,
                    active_tasks: Vec::new(),
                    config: HashMap::new(),
                },
                data_visibility: DataVisibilityMask::new(
                    vec![], // No readable phases by default
                    vec![], // No writable phases by default
                    false,  // No encrypted data by default
                ),
                is_active: phase == self.current_phase,
            };
            
            self.phase_states.insert(phase, state);
        }
        
        Ok(())
    }
    
    /// Define an allowed transition between phases
    pub fn allow_transition(&mut self, from: PhaseId, to: PhaseId) {
        self.allowed_transitions.insert((from, to), true);
    }
    
    /// Check if a transition between phases is allowed
    pub fn is_transition_allowed(&self, from: PhaseId, to: PhaseId) -> bool {
        *self.allowed_transitions.get(&(from, to)).unwrap_or(&false)
    }
    
    /// Validate a transition request
    pub fn validate_transition(&self, request: &TransitionRequest) -> TransitionResult {
        // Check if phases are valid
        if !self.phase_states.contains_key(&request.from_phase) {
            return TransitionResult::Failed(format!(
                "Source phase {:?} is not initialized",
                request.from_phase
            ));
        }
        
        if !self.phase_states.contains_key(&request.to_phase) {
            return TransitionResult::Failed(format!(
                "Target phase {:?} is not initialized",
                request.to_phase
            ));
        }
        
        // Check if transition is allowed
        if !self.is_transition_allowed(request.from_phase, request.to_phase) {
            return TransitionResult::Failed(format!(
                "Transition from phase {:?} to phase {:?} is not allowed",
                request.from_phase, request.to_phase
            ));
        }
        
        TransitionResult::Success
    }
    
    /// Execute a phase transition
    pub fn execute_transition(&mut self, request: TransitionRequest) -> TransitionResult {
        // Log the transition attempt
        let event = TransitionEvent {
            timestamp: std::time::SystemTime::now(),
            from_phase: request.from_phase,
            to_phase: request.to_phase,
            result: TransitionResult::RequiresValidation,
        };
        self.transition_history.push(event);
        
        // Validate the transition
        let validation_result = self.validate_transition(&request);
        if validation_result != TransitionResult::Success {
            // Update the last event with the failure result
            if let Some(last_event) = self.transition_history.last_mut() {
                last_event.result = validation_result.clone();
            }
            return validation_result;
        }
        
        // Perform data migration
        let migration_result = self.migrate_data(request.from_phase, request.to_phase);
        if migration_result != TransitionResult::Success {
            // Update the last event with the failure result
            if let Some(last_event) = self.transition_history.last_mut() {
                last_event.result = migration_result.clone();
            }
            return migration_result;
        }
        
        // Update current phase
        self.current_phase = request.to_phase;
        
        // Update phase states
        for (phase_id, state) in self.phase_states.iter_mut() {
            state.is_active = *phase_id == self.current_phase;
        }
        
        // Update the last event with success
        if let Some(last_event) = self.transition_history.last_mut() {
            last_event.result = TransitionResult::Success;
        }
        
        TransitionResult::Success
    }
    
    /// Migrate data between phases during a transition
    fn migrate_data(&mut self, _from_phase: PhaseId, _to_phase: PhaseId) -> TransitionResult {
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
        self.current_phase
    }
    
    /// Get the state of a specific phase
    pub fn phase_state(&self, phase: PhaseId) -> Option<&PhaseState> {
        self.phase_states.get(&phase)
    }
    
    /// Update the execution context for a phase
    pub fn update_execution_context<F>(
        &mut self,
        phase: PhaseId,
        updater: F,
    ) -> Result<(), String>
    where
        F: FnOnce(&mut PhaseExecutionContext),
    {
        let state = self.phase_states.get_mut(&phase)
            .ok_or_else(|| format!("Phase {:?} not found", phase))?;
        
        updater(&mut state.execution_context);
        Ok(())
    }
    
    /// Get transition history for auditing
    pub fn transition_history(&self) -> &[TransitionEvent] {
        &self.transition_history
    }
    
    /// Fold data for a specific phase (prepare for secure transmission)
    pub fn fold_data<T: serde::Serialize>(
        &self,
        data: &T,
        _target_phase: PhaseId,
    ) -> Result<Vec<u8>, String> {
        // In a real implementation, this would apply mathematical transformations
        // to distribute data across phase dimensions, making it appear as noise
        
        // For now, we'll serialize the data as a placeholder
        match serde_json::to_vec(data) {
            Ok(serialized) => Ok(serialized),
            Err(e) => Err(format!("Serialization failed: {}", e)),
        }
    }
    
    /// Unfold data from a specific phase (recover from secure transmission)
    pub fn unfold_data<T: serde::de::DeserializeOwned>(
        &self,
        folded_data: &[u8],
    ) -> Result<T, String> {
        // In a real implementation, this would apply inverse transformations
        // to recover original data from its folded form
        
        // For now, we'll deserialize the data as a placeholder
        match serde_json::from_slice(folded_data) {
            Ok(deserialized) => Ok(deserialized),
            Err(e) => Err(format!("Deserialization failed: {}", e)),
        }
    }
}

/// Phase transition manager with high-level APIs
#[derive(Debug)]
pub struct PhaseTransitionManager {
    /// The underlying scheduler
    scheduler: TransitionScheduler,
}

impl PhaseTransitionManager {
    /// Create a new phase transition manager
    pub fn new(memory_manager: Arc<Mutex<PhaseMemoryManager>>) -> Self {
        Self {
            scheduler: TransitionScheduler::new(memory_manager),
        }
    }
    
    /// Initialize the manager with a set of phases
    pub fn initialize(&mut self, phases: Vec<PhaseId>) -> Result<(), String> {
        self.scheduler.initialize_phases(phases)
    }
    
    /// Define allowed transitions between phases
    pub fn define_transitions(&mut self, transitions: Vec<(PhaseId, PhaseId)>) {
        for (from, to) in transitions {
            self.scheduler.allow_transition(from, to);
        }
    }
    
    /// Perform a phase transition
    pub fn transition_to(&mut self, target_phase: PhaseId) -> TransitionResult {
        let request = TransitionRequest {
            from_phase: self.scheduler.current_phase(),
            to_phase: target_phase,
            condition_description: None,
        };
        
        self.scheduler.execute_transition(request)
    }
    
    /// Perform a conditional phase transition
    pub fn transition_to_conditional(
        &mut self,
        target_phase: PhaseId,
        condition_description: String,
    ) -> TransitionResult {
        let request = TransitionRequest {
            from_phase: self.scheduler.current_phase(),
            to_phase: target_phase,
            condition_description: Some(condition_description),
        };
        
        self.scheduler.execute_transition(request)
    }
    
    /// Get the current phase
    pub fn current_phase(&self) -> PhaseId {
        self.scheduler.current_phase()
    }
    
    /// Get transition history
    pub fn transition_history(&self) -> &[TransitionEvent] {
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
    fn test_transition_scheduler_creation() {
        let memory_manager = Arc::new(Mutex::new(PhaseMemoryManager::new()));
        let scheduler = TransitionScheduler::new(memory_manager);
        
        assert_eq!(scheduler.current_phase(), PhaseId(0));
        assert!(scheduler.transition_history().is_empty());
    }
    
    #[test]
    fn test_phase_initialization() {
        let memory_manager = Arc::new(Mutex::new(PhaseMemoryManager::new()));
        let mut scheduler = TransitionScheduler::new(memory_manager);
        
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
        let mut scheduler = TransitionScheduler::new(memory_manager);
        
        scheduler.allow_transition(PhaseId(0), PhaseId(1));
        
        assert!(scheduler.is_transition_allowed(PhaseId(0), PhaseId(1)));
        assert!(!scheduler.is_transition_allowed(PhaseId(1), PhaseId(0)));
    }
    
    #[test]
    fn test_transition_validation_success() {
        let memory_manager = Arc::new(Mutex::new(PhaseMemoryManager::new()));
        let mut scheduler = TransitionScheduler::new(memory_manager);
        
        // Initialize phases
        let phases = vec![PhaseId(0), PhaseId(1)];
        scheduler.initialize_phases(phases).unwrap();
        
        // Allow transition
        scheduler.allow_transition(PhaseId(0), PhaseId(1));
        
        // Create valid request
        let request = TransitionRequest {
            from_phase: PhaseId(0),
            to_phase: PhaseId(1),
            condition_description: None,
        };
        
        assert_eq!(scheduler.validate_transition(&request), TransitionResult::Success);
    }
    
    #[test]
    fn test_transition_validation_failure() {
        let memory_manager = Arc::new(Mutex::new(PhaseMemoryManager::new()));
        let scheduler = TransitionScheduler::new(memory_manager);
        
        // Create invalid request (uninitialized phases)
        let request = TransitionRequest {
            from_phase: PhaseId(0),
            to_phase: PhaseId(1),
            condition_description: None,
        };
        
        match scheduler.validate_transition(&request) {
            TransitionResult::Failed(_) => {}, // Expected
            _ => panic!("Expected validation failure"),
        }
    }
    
    #[test]
    fn test_phase_transition_execution() {
        let memory_manager = Arc::new(Mutex::new(PhaseMemoryManager::new()));
        let mut scheduler = TransitionScheduler::new(memory_manager);
        
        // Initialize phases
        let phases = vec![PhaseId(0), PhaseId(1)];
        scheduler.initialize_phases(phases).unwrap();
        
        // Allow transition
        scheduler.allow_transition(PhaseId(0), PhaseId(1));
        
        // Execute transition
        let request = TransitionRequest {
            from_phase: PhaseId(0),
            to_phase: PhaseId(1),
            condition_description: None,
        };
        
        assert_eq!(scheduler.execute_transition(request), TransitionResult::Success);
        assert_eq!(scheduler.current_phase(), PhaseId(1));
    }
    
    #[test]
    fn test_phase_transition_manager() {
        let memory_manager = Arc::new(Mutex::new(PhaseMemoryManager::new()));
        let mut manager = PhaseTransitionManager::new(memory_manager);
        
        // Initialize
        let phases = vec![PhaseId(0), PhaseId(1), PhaseId(2)];
        assert!(manager.initialize(phases).is_ok());
        
        // Define transitions
        manager.define_transitions(vec![
            (PhaseId(0), PhaseId(1)),
            (PhaseId(1), PhaseId(2)),
        ]);
        
        // Perform transitions
        assert_eq!(manager.transition_to(PhaseId(1)), TransitionResult::Success);
        assert_eq!(manager.current_phase(), PhaseId(1));
        
        assert_eq!(manager.transition_to(PhaseId(2)), TransitionResult::Success);
        assert_eq!(manager.current_phase(), PhaseId(2));
    }
    
    #[test]
    fn test_data_folding_unfolding() {
        let memory_manager = Arc::new(Mutex::new(PhaseMemoryManager::new()));
        let scheduler = TransitionScheduler::new(memory_manager);
        
        // Test data folding
        let test_data = "Hello, 4D world!";
        let folded = scheduler.fold_data(&test_data, PhaseId(1)).unwrap();
        assert!(!folded.is_empty());
        
        // Test data unfolding
        let unfolded: String = scheduler.unfold_data(&folded).unwrap();
        assert_eq!(unfolded, test_data);
    }
}