//! Tetra Debugger for Phase States
//!
//! Provides debugging capabilities for inspecting phase states, transitions,
//! and execution flow in Tetra programs.

use std::collections::HashMap;
use std::fmt;

/// Debug level for controlling verbosity
#[derive(Debug, Clone, PartialEq)]
pub enum DebugLevel {
    /// No debugging output
    None,
    /// Basic debugging information
    Info,
    /// Detailed debugging information
    Verbose,
    /// All debugging information including internal states
    Trace,
}

/// Represents the state of a phase during debugging
#[derive(Debug, Clone)]
pub struct PhaseState {
    /// Unique identifier for the phase
    pub id: u32,
    /// Current execution context
    pub context: String,
    /// Variables in scope
    pub variables: HashMap<String, String>,
    /// Call stack
    pub call_stack: Vec<String>,
    /// Memory usage information
    pub memory_info: MemoryInfo,
    /// Timestamp of when this state was captured
    pub timestamp: std::time::SystemTime,
}

/// Memory information for a phase state
#[derive(Debug, Clone)]
pub struct MemoryInfo {
    /// Total memory allocated
    pub allocated_bytes: usize,
    /// Memory used by variables
    pub variable_memory: usize,
    /// Memory used by call stack
    pub stack_memory: usize,
}

impl fmt::Display for PhaseState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "Phase State (ID: {})", self.id)?;
        writeln!(f, "  Context: {}", self.context)?;
        writeln!(f, "  Timestamp: {:?}", self.timestamp)?;
        writeln!(f, "  Memory:")?;
        writeln!(f, "    Allocated: {} bytes", self.memory_info.allocated_bytes)?;
        writeln!(f, "    Variables: {} bytes", self.memory_info.variable_memory)?;
        writeln!(f, "    Stack: {} bytes", self.memory_info.stack_memory)?;
        writeln!(f, "  Variables:")?;
        for (name, value) in &self.variables {
            writeln!(f, "    {}: {}", name, value)?;
        }
        writeln!(f, "  Call Stack:")?;
        for (i, frame) in self.call_stack.iter().enumerate() {
            writeln!(f, "    {}: {}", i, frame)?;
        }
        Ok(())
    }
}

/// Debugger for Tetra phase states
pub struct PhaseDebugger {
    /// Current debug level
    debug_level: DebugLevel,
    /// Captured phase states
    phase_states: Vec<PhaseState>,
    /// Breakpoints set by the user
    breakpoints: HashMap<u32, Vec<String>>,
    /// Whether debugging is enabled
    enabled: bool,
}

impl PhaseDebugger {
    /// Create a new debugger
    pub fn new(debug_level: DebugLevel) -> Self {
        Self {
            debug_level,
            phase_states: Vec::new(),
            breakpoints: HashMap::new(),
            enabled: true,
        }
    }

    /// Enable or disable debugging
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    /// Set a breakpoint at a specific phase and context
    pub fn set_breakpoint(&mut self, phase_id: u32, context: &str) {
        self.breakpoints
            .entry(phase_id)
            .or_insert_with(Vec::new)
            .push(context.to_string());
    }

    /// Remove a breakpoint
    pub fn remove_breakpoint(&mut self, phase_id: u32, context: &str) {
        if let Some(contexts) = self.breakpoints.get_mut(&phase_id) {
            contexts.retain(|c| c != context);
            if contexts.is_empty() {
                self.breakpoints.remove(&phase_id);
            }
        }
    }

    /// Check if there's a breakpoint at the given phase and context
    pub fn has_breakpoint(&self, phase_id: u32, context: &str) -> bool {
        if let Some(contexts) = self.breakpoints.get(&phase_id) {
            contexts.contains(&context.to_string())
        } else {
            false
        }
    }

    /// Capture the current phase state for debugging
    pub fn capture_state(&mut self, phase_id: u32, context: &str, variables: HashMap<String, String>) {
        if !self.enabled || self.debug_level == DebugLevel::None {
            return;
        }

        let state = PhaseState {
            id: phase_id,
            context: context.to_string(),
            variables,
            call_stack: vec!["main".to_string()], // Simplified for this example
            memory_info: MemoryInfo {
                allocated_bytes: 1024,
                variable_memory: 512,
                stack_memory: 256,
            },
            timestamp: std::time::SystemTime::now(),
        };

        self.phase_states.push(state);

        // Print debug information if appropriate level
        match self.debug_level {
            DebugLevel::Info | DebugLevel::Verbose | DebugLevel::Trace => {
                println!("[DEBUG] Captured phase state:");
                println!("{}", self.phase_states.last().unwrap());
            }
            DebugLevel::None => {}
        }
    }

    /// Get all captured phase states
    pub fn get_phase_states(&self) -> &[PhaseState] {
        &self.phase_states
    }

    /// Clear all captured states
    pub fn clear_states(&mut self) {
        self.phase_states.clear();
    }

    /// Print a summary of all captured states
    pub fn print_summary(&self) {
        println!("=== Phase Debugger Summary ===");
        println!("Total captured states: {}", self.phase_states.len());
        println!("Breakpoints set: {}", self.breakpoints.len());
        
        for (phase_id, contexts) in &self.breakpoints {
            println!("  Phase {}: {:?}", phase_id, contexts);
        }
        
        if !self.phase_states.is_empty() {
            println!("\nRecent states:");
            // Show last 5 states
            let start_index = if self.phase_states.len() > 5 {
                self.phase_states.len() - 5
            } else {
                0
            };
            
            for state in &self.phase_states[start_index..] {
                println!("  Phase {} @ {}: {} variables", 
                         state.id, 
                         state.context, 
                         state.variables.len());
            }
        }
    }
}

/// Debug session for interactive debugging
pub struct DebugSession {
    /// The debugger instance
    debugger: PhaseDebugger,
    /// Current position in execution
    current_position: usize,
}

impl DebugSession {
    /// Create a new debug session
    pub fn new(debugger: PhaseDebugger) -> Self {
        Self {
            debugger,
            current_position: 0,
        }
    }

    /// Step to the next captured state
    pub fn step(&mut self) -> Option<&PhaseState> {
        if self.current_position < self.debugger.phase_states.len() {
            let state = &self.debugger.phase_states[self.current_position];
            self.current_position += 1;
            Some(state)
        } else {
            None
        }
    }

    /// Continue execution until next breakpoint
    pub fn continue_execution(&mut self) -> Vec<&PhaseState> {
        let mut hit_states = Vec::new();
        
        while self.current_position < self.debugger.phase_states.len() {
            let state = &self.debugger.phase_states[self.current_position];
            self.current_position += 1;
            
            if self.debugger.has_breakpoint(state.id, &state.context) {
                hit_states.push(state);
                break;
            }
        }
        
        hit_states
    }

    /// Get current debugger state
    pub fn get_debugger(&self) -> &PhaseDebugger {
        &self.debugger
    }

    /// Reset the debug session to the beginning
    pub fn reset(&mut self) {
        self.current_position = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_debugger_creation() {
        let debugger = PhaseDebugger::new(DebugLevel::Info);
        assert_eq!(debugger.debug_level, DebugLevel::Info);
        assert!(debugger.enabled);
    }

    #[test]
    fn test_breakpoint_management() {
        let mut debugger = PhaseDebugger::new(DebugLevel::Info);
        debugger.set_breakpoint(1, "main");
        assert!(debugger.has_breakpoint(1, "main"));
        
        debugger.remove_breakpoint(1, "main");
        assert!(!debugger.has_breakpoint(1, "main"));
    }

    #[test]
    fn test_state_capture() {
        let mut debugger = PhaseDebugger::new(DebugLevel::Info);
        let mut variables = HashMap::new();
        variables.insert("x".to_string(), "42".to_string());
        
        debugger.capture_state(1, "main", variables);
        assert_eq!(debugger.get_phase_states().len(), 1);
    }

    #[test]
    fn test_debug_session() {
        let mut debugger = PhaseDebugger::new(DebugLevel::Info);
        let mut variables = HashMap::new();
        variables.insert("x".to_string(), "42".to_string());
        debugger.capture_state(1, "main", variables);
        
        let mut session = DebugSession::new(debugger);
        let state = session.step();
        assert!(state.is_some());
        
        let no_more = session.step();
        assert!(no_more.is_none());
    }
}