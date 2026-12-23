//! Genuine Tetra-Lang integration (Objective A / Architecture Section 04).
//!
//! The Rust code in [`generated`] is produced at build time by the actual
//! Tetra-Lang compiler (parser -> typechecker -> Rust code generator) from
//! `resources/tetramesh_tetra_phase.tetra`. It exercises the compiler-supported
//! phase subset:
//!
//! - `phase_transition(to)` / `phase_get()`
//! - `phase_write(slot, value)` / `phase_read(slot)` (phase-local memory)
//! - `fold_scalar(value, key)` / `unfold_scalar(folded, key)` (phase-bound
//!   opaque scalar folding) and `folded_observe`
//! - labeled `superpose { Phase(n): expr, ... }` across phase contexts
//!
//! The generated runtime is self-contained and thread-local. [`TetraPhaseRuntime`]
//! wraps it with TetraMesh's [`Phase`] enum and explicit phase-bound handles so
//! callers get a checked API rather than raw phase ids. Per Section 4.1 this is
//! a software lifecycle/orchestration abstraction, not a physical 4D or
//! cryptographic claim.

use crate::phase::Phase;

#[allow(unused_parens)]
#[allow(dead_code, unused_imports, unused_variables)]
#[allow(clippy::all)]
mod generated {
    include!(concat!(env!("OUT_DIR"), "/tetramesh_tetra_phase.rs"));
}

pub use generated::{
    tetra_fold_scalar, tetra_folded_observe, tetra_lifecycle_transition, tetra_phase_clear,
    tetra_phase_current, tetra_phase_enter, tetra_phase_has, tetra_phase_read, tetra_phase_reset,
    tetra_phase_write, tetra_superpose_phase_ids, tetra_superpose_phase_sum,
    tetra_unfold_scalar,
};

/// An opaque, phase-bound folded scalar handle (Section 4.6).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhaseBoundHandle {
    /// The TetraMesh phase this handle is bound to.
    pub bound_phase: Phase,
    /// The folded bits produced by the Tetra-Lang `fold_scalar` builtin.
    pub bits: u64,
    /// The 3D-observable projection produced by `folded_observe` (never the
    /// original payload; provided for the Phase Explorer/diagnostics).
    pub observation: f64,
}

/// Errors from phase-bound folding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FoldError {
    PhaseMismatch { bound: Phase, current: Phase },
    InvalidPhase(u32),
}

impl std::fmt::Display for FoldError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FoldError::PhaseMismatch { bound, current } => write!(
                f,
                "phase mismatch: handle bound to {bound:?}, current phase is {current:?}"
            ),
            FoldError::InvalidPhase(id) => write!(f, "invalid TetraMesh phase id {id}"),
        }
    }
}

impl std::error::Error for FoldError {}

/// Safe wrapper around the Tetra-Lang-generated phase/fold/superpose kernel.
pub struct TetraPhaseRuntime;

impl TetraPhaseRuntime {
    /// Transition the thread-local Tetra-Lang phase state to `phase`, returning
    /// the previous TetraMesh phase (if it maps to a known phase id).
    pub fn enter_phase(phase: Phase) -> Option<Phase> {
        let prev = tetra_phase_enter(phase.id() as u64) as u32;
        Phase::from_id(prev)
    }

    /// Current thread-local Tetra-Lang phase mapped to [`Phase`].
    pub fn current_phase() -> Option<Phase> {
        Phase::from_id(tetra_phase_current() as u32)
    }

    /// Apply a validated lifecycle transition using the generated Tetra-Lang
    /// transition declarations. Syncs the generated source phase first so the
    /// transition's source-phase assertion matches the Rust lifecycle engine.
    pub fn apply_lifecycle_transition(from: Phase, to: Phase) -> bool {
        let _ = tetra_phase_enter(from.id() as u64);
        tetra_lifecycle_transition(from.id() as u64, to.id() as u64) == 1
    }

    /// Fold a raw 64-bit value (preserved bit-exactly through the f64 carrier)
    /// into an opaque handle bound to `bound_phase`.
    pub fn fold_u64_bits(value: u64, bound_phase: Phase, key: u64) -> PhaseBoundHandle {
        let prev = tetra_phase_enter(bound_phase.id() as u64);
        let carrier = f64::from_bits(value);
        let bits = tetra_fold_scalar(carrier, key);
        let observation = tetra_folded_observe(bits);
        let _ = tetra_phase_enter(prev);
        PhaseBoundHandle {
            bound_phase,
            bits,
            observation,
        }
    }

    /// Unfold a handle. Succeeds only when the thread-local Tetra-Lang phase is
    /// the handle's bound phase (Section 4.6); otherwise returns
    /// [`FoldError::PhaseMismatch`] without attempting the unfold.
    pub fn unfold_u64_bits(handle: &PhaseBoundHandle, key: u64) -> Result<u64, FoldError> {
        let raw_current = tetra_phase_current() as u32;
        let current = Phase::from_id(raw_current).ok_or(FoldError::InvalidPhase(raw_current))?;
        if current != handle.bound_phase {
            return Err(FoldError::PhaseMismatch {
                bound: handle.bound_phase,
                current,
            });
        }
        let value = tetra_unfold_scalar(handle.bits, key);
        Ok(value.to_bits())
    }

    /// Phase-local memory write in the current Tetra-Lang phase.
    pub fn phase_local_write(slot: u64, value: u64) -> u64 {
        tetra_phase_write(slot, value)
    }

    /// Phase-local memory read in the current Tetra-Lang phase (0 if absent in
    /// this phase; phase-local memory is isolated between phases).
    pub fn phase_local_read(slot: u64) -> u64 {
        tetra_phase_read(slot)
    }

    /// Whether the current phase has a stored value for `slot`.
    pub fn phase_local_has(slot: u64) -> bool {
        tetra_phase_has(slot) != 0
    }

    /// Remove a slot from the current phase's local memory.
    pub fn phase_local_clear(slot: u64) -> bool {
        tetra_phase_clear(slot) != 0
    }

    /// Clear all phase-local slots for the current phase; returns removed count.
    pub fn phase_local_reset() -> u64 {
        tetra_phase_reset()
    }

    /// Evaluate a labeled superposition across phases 5, 6, and 7 and collapse
    /// the branch values with `+`, restoring the prior phase afterwards.
    pub fn superpose_phase_sum(a: u64, b: u64, c: u64) -> u64 {
        tetra_superpose_phase_sum(a, b, c)
    }

    /// The sum of the phase ids observed inside the labeled branches (5+6+7=18),
    /// useful as a runtime self-check of the generated superpose semantics.
    pub fn superpose_phase_id_sum() -> u64 {
        tetra_superpose_phase_ids()
    }
}

/// Derive a deterministic local fold key for a job handle from its session and
/// job ids (this is an opacity handle key, NOT a transport secret — TLS 1.3
/// provides confidentiality/integrity per Section 4.1/36).
pub fn job_phase_key(session_id: &crate::SessionId, job_id: &crate::JobId) -> u64 {
    let s = session_id.0.as_bytes();
    let j = job_id.0.as_bytes();
    let mut key = [0u8; 8];
    for i in 0..8 {
        key[i] = s[i] ^ j[i];
    }
    u64::from_le_bytes(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_phase_transition_and_memory_are_real() {
        // Reset to phase 0 on this thread.
        TetraPhaseRuntime::enter_phase(Phase::Idle);
        assert_eq!(TetraPhaseRuntime::current_phase(), Some(Phase::Idle));

        let prev = TetraPhaseRuntime::enter_phase(Phase::RemoteExecution);
        assert_eq!(prev, Some(Phase::Idle));
        assert_eq!(
            TetraPhaseRuntime::current_phase(),
            Some(Phase::RemoteExecution)
        );
        TetraPhaseRuntime::phase_local_write(1, 0xdead_beef);
        assert_eq!(TetraPhaseRuntime::phase_local_read(1), 0xdead_beef);

        // Phase-local memory is invisible in another phase.
        TetraPhaseRuntime::enter_phase(Phase::Authentication);
        assert_eq!(TetraPhaseRuntime::phase_local_read(1), 0);
        TetraPhaseRuntime::enter_phase(Phase::Idle);
    }

    #[test]
    fn generated_fold_unfold_is_phase_bound_and_opaque() {
        TetraPhaseRuntime::enter_phase(Phase::Idle);
        let payload: u64 = 0x1234_5678_9abc_def0;
        let key: u64 = 0xfeed_face_cafe_beef;
        let handle = TetraPhaseRuntime::fold_u64_bits(payload, Phase::WorkloadDistribution, key);

        // Folded bits are not the payload and observation is not the payload.
        assert_ne!(handle.bits, payload);
        assert_ne!(handle.observation.to_bits(), payload);

        // Correct phase succeeds and recovers the exact bits.
        TetraPhaseRuntime::enter_phase(Phase::WorkloadDistribution);
        let recovered = TetraPhaseRuntime::unfold_u64_bits(&handle, key).unwrap();
        assert_eq!(recovered, payload);

        // Wrong phase is rejected explicitly by the checked wrapper.
        TetraPhaseRuntime::enter_phase(Phase::ResultVerification);
        assert_eq!(
            TetraPhaseRuntime::unfold_u64_bits(&handle, key),
            Err(FoldError::PhaseMismatch {
                bound: Phase::WorkloadDistribution,
                current: Phase::ResultVerification
            })
        );
        TetraPhaseRuntime::enter_phase(Phase::Idle);
    }

    #[test]
    fn generated_lifecycle_transitions_cover_state_machine() {
        let phases = [
            Phase::Idle,
            Phase::Discovery,
            Phase::Authentication,
            Phase::CapabilityNegotiation,
            Phase::WorkloadPreparation,
            Phase::WorkloadDistribution,
            Phase::RemoteExecution,
            Phase::ResultVerification,
            Phase::Completion,
            Phase::Recovery,
        ];
        for from in phases {
            for to in from.valid_transitions() {
                assert!(
                    TetraPhaseRuntime::apply_lifecycle_transition(from, to),
                    "missing generated transition {from:?} -> {to:?}"
                );
                assert_eq!(TetraPhaseRuntime::current_phase(), Some(to));
            }
        }
        // An undeclared transition is rejected without moving the phase.
        let _ = TetraPhaseRuntime::enter_phase(Phase::Idle);
        assert!(!TetraPhaseRuntime::apply_lifecycle_transition(
            Phase::Idle,
            Phase::Completion
        ));
        assert_eq!(TetraPhaseRuntime::current_phase(), Some(Phase::Idle));
    }

    #[test]
    fn generated_phase_local_clear_reset_has() {
        TetraPhaseRuntime::enter_phase(Phase::RemoteExecution);
        TetraPhaseRuntime::phase_local_reset();
        assert!(!TetraPhaseRuntime::phase_local_has(7));
        TetraPhaseRuntime::phase_local_write(7, 42);
        assert!(TetraPhaseRuntime::phase_local_has(7));
        assert_eq!(TetraPhaseRuntime::phase_local_read(7), 42);
        assert!(TetraPhaseRuntime::phase_local_clear(7));
        assert!(!TetraPhaseRuntime::phase_local_has(7));
        TetraPhaseRuntime::phase_local_write(1, 10);
        TetraPhaseRuntime::phase_local_write(2, 20);
        assert_eq!(TetraPhaseRuntime::phase_local_reset(), 2);
        assert_eq!(TetraPhaseRuntime::phase_local_read(1), 0);
        let _ = TetraPhaseRuntime::enter_phase(Phase::Idle);
    }

    #[test]
    fn generated_labeled_superpose_switches_phases_and_restores() {
        TetraPhaseRuntime::enter_phase(Phase::Idle);
        assert_eq!(TetraPhaseRuntime::superpose_phase_id_sum(), 5 + 6 + 7);
        assert_eq!(TetraPhaseRuntime::superpose_phase_sum(10, 20, 30), 60);
        // Prior phase restored after superposition.
        assert_eq!(TetraPhaseRuntime::current_phase(), Some(Phase::Idle));
    }
}
