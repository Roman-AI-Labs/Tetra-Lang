//! Type error definitions for the Tetra type checker.
//!
//! Provides structured error types for various type-checking failures,
//! including type mismatches, phase incompatibilities, and scope errors.

use crate::compiler::parser::ast::PhaseId;

/// Result type for type-checking operations.
pub type TypeResult<T> = Result<T, TypeError>;

/// Represents a type error encountered during type checking.
#[derive(Debug, Clone, PartialEq)]
pub enum TypeError {
    /// A type mismatch between expected and actual types.
    TypeMismatch {
        expected: String,
        actual: String,
        context: String,
    },

    /// Attempt to use a variable that hasn't been declared.
    UndefinedVariable {
        name: String,
    },

    /// Attempt to use a function that hasn't been declared.
    UndefinedFunction {
        name: String,
    },

    /// Attempt to use a type that hasn't been declared.
    UndefinedType {
        name: String,
    },

    /// A binary operation between incompatible types.
    IncompatibleBinaryOp {
        op: String,
        left: String,
        right: String,
    },

    /// A unary operation on an incompatible type.
    IncompatibleUnaryOp {
        op: String,
        operand: String,
    },

    /// Invalid assignment type (let binding, reassignment).
    AssignmentMismatch {
        name: String,
        expected: String,
        actual: String,
    },

    /// Return type doesn't match the function's declared return type.
    ReturnTypeMismatch {
        expected: String,
        actual: String,
    },

    /// Function call argument count mismatch.
    ArgumentCountMismatch {
        function: String,
        expected: usize,
        actual: usize,
    },

    /// Function call argument type mismatch.
    ArgumentTypeMismatch {
        function: String,
        position: usize,
        expected: String,
        actual: String,
    },

    // ─── Phase-Specific Errors ───
    /// Phase annotation is invalid (out of bounds, malformed).
    InvalidPhaseAnnotation {
        phase: PhaseId,
        reason: String,
    },

    /// A phase-specific type is used in a context where the phase doesn't match.
    PhaseMismatch {
        expected_phase: String,
        actual_phase: String,
        context: String,
    },

    /// Two values from incompatible phases are used together.
    PhaseIncompatibility {
        phase_a: String,
        phase_b: String,
        context: String,
    },

    /// A transition targets a phase that is not reachable from the current context.
    UnreachablePhase {
        from_phase: String,
        to_phase: String,
    },

    /// A superposition expression contains branches with incompatible types.
    IncompatibleSuperpositionTypes {
        types: Vec<String>,
    },

    /// A fold operation on a non-foldable type.
    CannotFold {
        ty: String,
    },

    /// An unfold operation on a non-folded type.
    CannotUnfold {
        ty: String,
    },

    /// Generic type parameter not found.
    UndefinedGeneric {
        name: String,
    },

    /// A type constraint is not satisfied.
    ConstraintUnsatisfied {
        type_name: String,
        constraint: String,
    },

    /// Other/generic type error.
    Other {
        message: String,
    },
}

impl std::fmt::Display for TypeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TypeError::TypeMismatch { expected, actual, context } => {
                write!(
                    f,
                    "Type mismatch in {}: expected `{}`, but found `{}`",
                    context, expected, actual
                )
            }
            TypeError::UndefinedVariable { name } => {
                write!(f, "Undefined variable: `{}`", name)
            }
            TypeError::UndefinedFunction { name } => {
                write!(f, "Undefined function: `{}`", name)
            }
            TypeError::UndefinedType { name } => {
                write!(f, "Undefined type: `{}`", name)
            }
            TypeError::IncompatibleBinaryOp { op, left, right } => {
                write!(
                    f,
                    "Cannot apply `{}` to types `{}` and `{}`",
                    op, left, right
                )
            }
            TypeError::IncompatibleUnaryOp { op, operand } => {
                write!(
                    f,
                    "Cannot apply `{}` to type `{}`",
                    op, operand
                )
            }
            TypeError::AssignmentMismatch { name, expected, actual } => {
                write!(
                    f,
                    "Cannot assign to `{}`: expected `{}`, but found `{}`",
                    name, expected, actual
                )
            }
            TypeError::ReturnTypeMismatch { expected, actual } => {
                write!(
                    f,
                    "Return type mismatch: expected `{}`, but found `{}`",
                    expected, actual
                )
            }
            TypeError::ArgumentCountMismatch { function, expected, actual } => {
                write!(
                    f,
                    "Function `{}` expects {} arguments, but {} were provided",
                    function, expected, actual
                )
            }
            TypeError::ArgumentTypeMismatch { function, position, expected, actual } => {
                write!(
                    f,
                    "Argument {} to `{}` has wrong type: expected `{}`, but found `{}`",
                    position + 1,
                    function,
                    expected,
                    actual
                )
            }
            TypeError::InvalidPhaseAnnotation { phase, reason } => {
                write!(
                    f,
                    "Invalid phase annotation {:?}: {}",
                    phase, reason
                )
            }
            TypeError::PhaseMismatch { expected_phase, actual_phase, context } => {
                write!(
                    f,
                    "Phase mismatch in {}: expected phase `{}`, but found phase `{}`",
                    context, expected_phase, actual_phase
                )
            }
            TypeError::PhaseIncompatibility { phase_a, phase_b, context } => {
                write!(
                    f,
                    "Phase incompatibility in {}: phases `{}` and `{}` are not compatible",
                    context, phase_a, phase_b
                )
            }
            TypeError::UnreachablePhase { from_phase, to_phase } => {
                write!(
                    f,
                    "Cannot transition from phase `{}` to phase `{}`",
                    from_phase, to_phase
                )
            }
            TypeError::IncompatibleSuperpositionTypes { types } => {
                write!(
                    f,
                    "Superposition branches have incompatible types: {}",
                    types.join(", ")
                )
            }
            TypeError::CannotFold { ty } => {
                write!(f, "Cannot fold type `{}`", ty)
            }
            TypeError::CannotUnfold { ty } => {
                write!(f, "Cannot unfold type `{}`", ty)
            }
            TypeError::UndefinedGeneric { name } => {
                write!(f, "Undefined generic type parameter: `{}`", name)
            }
            TypeError::ConstraintUnsatisfied { type_name, constraint } => {
                write!(
                    f,
                    "Type `{}` does not satisfy constraint `{}`",
                    type_name, constraint
                )
            }
            TypeError::Other { message } => {
                write!(f, "Type error: {}", message)
            }
        }
    }
}

impl TypeError {
    /// Create a type mismatch error.
    pub fn type_mismatch(expected: String, actual: String, context: &str) -> Self {
        TypeError::TypeMismatch {
            expected,
            actual,
            context: context.to_string(),
        }
    }

    /// Create an undefined variable error.
    pub fn undefined_variable(name: &str) -> Self {
        TypeError::UndefinedVariable {
            name: name.to_string(),
        }
    }

    /// Create a phase mismatch error.
    pub fn phase_mismatch(expected_phase: String, actual_phase: String, context: &str) -> Self {
        TypeError::PhaseMismatch {
            expected_phase,
            actual_phase,
            context: context.to_string(),
        }
    }

    /// Create a phase incompatibility error.
    pub fn phase_incompatibility(phase_a: String, phase_b: String, context: &str) -> Self {
        TypeError::PhaseIncompatibility {
            phase_a,
            phase_b,
            context: context.to_string(),
        }
    }
}
