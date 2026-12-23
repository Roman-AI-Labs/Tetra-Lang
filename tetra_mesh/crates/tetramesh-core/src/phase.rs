//! Phase computation system for TetraMesh
//!
//! Implements the 10-phase lifecycle from the TetraMesh Architecture document (Section 04).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// The 10-phase lifecycle for TetraMesh sessions
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    Idle = 0,
    Discovery = 1,
    Authentication = 2,
    CapabilityNegotiation = 3,
    WorkloadPreparation = 4,
    WorkloadDistribution = 5,
    RemoteExecution = 6,
    ResultVerification = 7,
    Completion = 8,
    Recovery = 9,
}

impl Phase {
    /// Get the numeric ID of the phase
    pub fn id(&self) -> u32 {
        *self as u32
    }

    /// Get a Phase from its numeric ID
    pub fn from_id(id: u32) -> Option<Phase> {
        match id {
            0 => Some(Phase::Idle),
            1 => Some(Phase::Discovery),
            2 => Some(Phase::Authentication),
            3 => Some(Phase::CapabilityNegotiation),
            4 => Some(Phase::WorkloadPreparation),
            5 => Some(Phase::WorkloadDistribution),
            6 => Some(Phase::RemoteExecution),
            7 => Some(Phase::ResultVerification),
            8 => Some(Phase::Completion),
            9 => Some(Phase::Recovery),
            _ => None,
        }
    }

    /// Get all valid phase transitions
    pub fn valid_transitions(&self) -> Vec<Phase> {
        match self {
            Phase::Idle => vec![Phase::Discovery],
            Phase::Discovery => vec![Phase::Authentication, Phase::Idle],
            Phase::Authentication => vec![Phase::CapabilityNegotiation, Phase::Idle],
            Phase::CapabilityNegotiation => vec![Phase::WorkloadPreparation, Phase::Idle],
            Phase::WorkloadPreparation => vec![Phase::WorkloadDistribution, Phase::Idle],
            Phase::WorkloadDistribution => vec![Phase::RemoteExecution, Phase::Recovery],
            Phase::RemoteExecution => vec![Phase::ResultVerification, Phase::Recovery],
            Phase::ResultVerification => vec![Phase::Completion, Phase::Recovery],
            Phase::Completion => vec![Phase::Idle],
            Phase::Recovery => vec![Phase::WorkloadDistribution, Phase::Idle],
        }
    }
}

/// Phase context holding state for a session
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhaseContext {
    pub current_phase: Phase,
    pub phase_history: Vec<PhaseTransitionRecord>,
    pub phase_data: HashMap<u32, PhaseData>,
}

/// Record of a phase transition
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhaseTransitionRecord {
    pub from: Phase,
    pub to: Phase,
    pub timestamp: chrono::DateTime<chrono::Utc>,
    pub details: Option<String>,
}

/// Data associated with a specific phase
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhaseData {
    pub data: Vec<u8>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

/// Result of a phase transition attempt
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum TransitionResult {
    Success(PhaseContext),
    InvalidTransition {
        from: Phase,
        to: Phase,
        reason: String,
    },
    Error(String),
}

/// Phase engine responsible for managing phase transitions
pub struct PhaseEngine {
    context: PhaseContext,
}

impl PhaseEngine {
    /// Create a new phase engine with initial context
    pub fn new() -> Self {
        Self {
            context: PhaseContext {
                current_phase: Phase::Idle,
                phase_history: Vec::new(),
                phase_data: HashMap::new(),
            },
        }
    }

    /// Get the current phase context
    pub fn context(&self) -> &PhaseContext {
        &self.context
    }

    /// Attempt to transition to a new phase
    pub fn transition(&mut self, to: Phase) -> TransitionResult {
        let from = self.context.current_phase;
        
        // Check if transition is valid
        if !from.valid_transitions().contains(&to) {
            return TransitionResult::InvalidTransition {
                from,
                to,
                reason: format!("Invalid transition from {:?} to {:?}", from, to),
            };
        }
        
        // Record the transition
        let transition = PhaseTransitionRecord {
            from,
            to,
            timestamp: chrono::Utc::now(),
            details: None,
        };
        
        self.context.phase_history.push(transition);
        self.context.current_phase = to;
        
        TransitionResult::Success(self.context.clone())
    }
    
    /// Store data associated with a specific phase
    pub fn store_phase_data(&mut self, phase_id: u32, data: Vec<u8>) {
        let phase_data = PhaseData {
            data,
            created_at: chrono::Utc::now(),
        };
        self.context.phase_data.insert(phase_id, phase_data);
    }
    
    /// Retrieve data associated with a specific phase
    pub fn get_phase_data(&self, phase_id: u32) -> Option<&PhaseData> {
        self.context.phase_data.get(&phase_id)
    }
}

impl Default for PhaseEngine {
    fn default() -> Self {
        Self::new()
    }
}