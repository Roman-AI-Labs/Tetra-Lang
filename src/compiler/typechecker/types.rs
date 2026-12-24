//! Type system definitions for the Tetra type checker.
//!
//! Defines the core types, type environment, and phase bindings
//! used during type checking of Tetra programs.

use crate::compiler::parser::ast::PhaseId;

/// The core type representation in Tetra's type system.
#[derive(Debug, Clone, PartialEq)]
pub enum Type {
    // ─── Primitive Types ───
    /// Unit type: `()`
    Unit,
    /// Boolean type: `bool`
    Bool,
    /// Signed integer types
    I8,
    I16,
    I32,
    I64,
    /// Unsigned integer types
    U8,
    U16,
    U32,
    U64,
    /// Floating point types
    F32,
    F64,
    /// Character type: `char`
    Char,
    /// String type: `str` (unsized) or `String` (owned)
    String,

    // ─── Compound Types ───
    /// A named user-defined type (struct, enum, etc.)
    Named(String),
    /// Tuple type: `(T1, T2, ...)`
    Tuple(Vec<Type>),
    /// Array type: `[T; N]`
    Array(Box<Type>, usize),
    /// Slice type: `[T]`
    Slice(Box<Type>),
    /// Reference type: `&T`
    Reference(Box<Type>),
    /// Mutable reference type: `&mut T`
    MutableReference(Box<Type>),
    /// Function type: `fn(T1, T2, ...) -> R`
    Function(Vec<Type>, Box<Type>),
    /// Generic type parameter: `T` (with optional constraints)
    GenericParam(String, Vec<TypeBound>),

    // ─── 4D-Specific Types ───
    /// Phase-specific type: `T@Phase(n)` — a type tagged with a specific phase
    PhaseSpecific(Box<Type>, PhaseId),
    /// Superposition type: `Superposition<T1, T2, ...>`
    Superposition(Vec<Type>),
    /// Folded type: `Folded<T>`
    Folded(Box<Type>),
    /// Phase map type: `PhaseMap<K, V>`
    PhaseMap(Box<Type>, Box<Type>),

    // ─── Special Types ───
    /// Type error: used when type checking encounters an unresolvable type
    Error,
    /// Unknown/inference variable: type not yet determined
    Unknown,
}

/// A type constraint on a generic type parameter (e.g., `T: Display`)
#[derive(Debug, Clone, PartialEq)]
pub struct TypeBound {
    /// The trait/constraint name
    pub trait_name: String,
}

impl TypeBound {
    pub fn new(trait_name: String) -> Self {
        Self { trait_name }
    }
}

/// Kind of a type — categorizes types for high-level reasoning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeKind {
    /// Primitive value type (int, float, bool, etc.)
    Primitive,
    /// Compound/structural type
    Compound,
    /// Reference type
    Reference,
    /// Function type
    Function,
    /// Generic type parameter
    Generic,
    /// 4D-specific type
    FourDimensional,
    /// Error type
    Error,
}

// ============================================================================
// Type Conversion & Utility Methods
// ============================================================================

impl Type {
    /// Infer the `TypeKind` for this type.
    pub fn kind(&self) -> TypeKind {
        match self {
            Type::Unit | Type::Bool
            | Type::I8 | Type::I16 | Type::I32 | Type::I64
            | Type::U8 | Type::U16 | Type::U32 | Type::U64
            | Type::F32 | Type::F64
            | Type::Char | Type::String => TypeKind::Primitive,

            Type::Named(_) | Type::Tuple(_) | Type::Array(_, _) | Type::Slice(_) => {
                TypeKind::Compound
            }
            Type::Reference(_) | Type::MutableReference(_) => TypeKind::Reference,
            Type::Function(_, _) => TypeKind::Function,
            Type::GenericParam(_, _) => TypeKind::Generic,
            Type::PhaseSpecific(_, _) | Type::Superposition(_) | Type::Folded(_) | Type::PhaseMap(_, _) => {
                TypeKind::FourDimensional
            }
            Type::Error => TypeKind::Error,
            Type::Unknown => TypeKind::Error,
        }
    }

    /// Check if this type is a 4D type.
    pub fn is_4d(&self) -> bool {
        matches!(self.kind(), TypeKind::FourDimensional)
    }

    /// Check if this type is a primitive numeric type.
    pub fn is_numeric(&self) -> bool {
        matches!(
            self,
            Type::I8 | Type::I16 | Type::I32 | Type::I64
            | Type::U8 | Type::U16 | Type::U32 | Type::U64
            | Type::F32 | Type::F64
        )
    }

    /// Check if this type is an integer type.
    pub fn is_integer(&self) -> bool {
        matches!(
            self,
            Type::I8 | Type::I16 | Type::I32 | Type::I64
            | Type::U8 | Type::U16 | Type::U32 | Type::U64
        )
    }

    /// Check if this type is a floating-point type.
    pub fn is_float(&self) -> bool {
        matches!(self, Type::F32 | Type::F64)
    }

    /// Return a human-readable name for this type.
    pub fn name(&self) -> String {
        match self {
            Type::Unit => "()".to_string(),
            Type::Bool => "bool".to_string(),
            Type::I8 => "i8".to_string(),
            Type::I16 => "i16".to_string(),
            Type::I32 => "i32".to_string(),
            Type::I64 => "i64".to_string(),
            Type::U8 => "u8".to_string(),
            Type::U16 => "u16".to_string(),
            Type::U32 => "u32".to_string(),
            Type::U64 => "u64".to_string(),
            Type::F32 => "f32".to_string(),
            Type::F64 => "f64".to_string(),
            Type::Char => "char".to_string(),
            Type::String => "String".to_string(),
            Type::Named(name) => name.clone(),
            Type::Tuple(types) => {
                let inner: Vec<String> = types.iter().map(|t| t.name()).collect();
                format!("({})", inner.join(", "))
            }
            Type::Array(ty, n) => format!("[{}; {}]", ty.name(), n),
            Type::Slice(ty) => format!("[{}]", ty.name()),
            Type::Reference(ty) => format!("&{}", ty.name()),
            Type::MutableReference(ty) => format!("&mut {}", ty.name()),
            Type::Function(params, ret) => {
                let p: Vec<String> = params.iter().map(|t| t.name()).collect();
                format!("fn({}) -> {}", p.join(", "), ret.name())
            }
            Type::GenericParam(name, constraints) => {
                if constraints.is_empty() {
                    name.clone()
                } else {
                    let c: Vec<String> = constraints.iter().map(|c| c.trait_name.clone()).collect();
                    format!("{}: {}", name, c.join(" + "))
                }
            }
            Type::PhaseSpecific(ty, phase) => {
                format!("{}@Phase({:?})", ty.name(), phase)
            }
            Type::Superposition(types) => {
                let inner: Vec<String> = types.iter().map(|t| t.name()).collect();
                format!("Superposition<{}>", inner.join(", "))
            }
            Type::Folded(ty) => format!("Folded<{}>", ty.name()),
            Type::PhaseMap(k, v) => format!("PhaseMap<{}, {}>", k.name(), v.name()),
            Type::Error => "<error>".to_string(),
            Type::Unknown => "<unknown>".to_string(),
        }
    }
}

// ============================================================================
// Phase Bindings
// ============================================================================

/// Associates a type with a phase binding — used for tracking phase-annotated
/// variables during type checking.
#[derive(Debug, Clone, PartialEq)]
pub struct PhaseBinding {
    /// The base type of the value
    pub ty: Type,
    /// The phase this value is bound to
    pub phase: Option<PhaseId>,
}

impl PhaseBinding {
    pub fn new(ty: Type, phase: Option<PhaseId>) -> Self {
        Self { ty, phase }
    }

    /// Check if this binding is compatible with another phase.
    /// Returns true if the two phases overlap or if either is unbound.
    pub fn is_phase_compatible_with(&self, other_phase: Option<&PhaseId>) -> bool {
        match (&self.phase, other_phase) {
            (None, _) | (_, None) => true,
            (Some(a), Some(b)) => phases_overlap(a, b),
        }
    }
}

/// Check whether two phase IDs overlap (i.e., are compatible).
pub fn phases_overlap(a: &PhaseId, b: &PhaseId) -> bool {
    use PhaseId::*;
    match (a, b) {
        (Single(n1), Single(n2)) => n1 == n2,
        (Single(n), Range(start, end)) => n >= start && n < end,
        (Range(start, end), Single(n)) => n >= start && n < end,
        (Range(s1, e1), Range(s2, e2)) => s1 < e2 && s2 < e1,
    }
}

// ============================================================================
// Type Environment
// ============================================================================

/// The type environment tracks variable bindings, function signatures,
/// and type definitions visible in the current scope.
#[derive(Debug, Clone)]
pub struct TypeEnv {
    /// Variable bindings: name -> (Type, optional phase)
    variables: Vec<(String, (Type, Option<PhaseId>))>,
    /// Function signatures: name -> (param types, return type, optional phase)
    functions: Vec<(String, (Vec<Type>, Option<Type>, Option<PhaseId>))>,
    /// User-defined types: name -> Type
    user_types: Vec<(String, Type)>,
    /// Generic type parameters in scope: name -> Type
    generics: Vec<(String, Type)>,
    /// Nested scopes count for scope management
    scope_count: usize,
}

impl TypeEnv {
    /// Create a new, empty type environment.
    pub fn new() -> Self {
        Self {
            variables: Vec::new(),
            functions: Vec::new(),
            user_types: Vec::new(),
            generics: Vec::new(),
            scope_count: 0,
        }
    }

    /// Enter a new scope.
    pub fn enter_scope(&mut self) {
        self.scope_count += 1;
    }

    /// Exit the current scope, removing all bindings in it.
    pub fn exit_scope(&mut self) {
        if self.scope_count > 0 {
            self.scope_count -= 1;
        }
        // In a simple implementation, we don't track per-scope entries yet.
        // A more sophisticated implementation would use a stack of scopes.
    }

    /// Look up a variable by name.
    pub fn lookup_variable(&self, name: &str) -> Option<(Type, Option<PhaseId>)> {
        self.variables
            .iter()
            .rev()
            .find(|(n, _)| n == name)
            .map(|(_, binding)| binding.clone())
    }

    /// Insert a variable binding.
    pub fn insert_variable(&mut self, name: String, ty: Type, phase: Option<PhaseId>) {
        // Remove any existing binding with the same name (shadowing)
        self.variables.retain(|(n, _)| n != &name);
        self.variables.push((name, (ty, phase)));
    }

    /// Look up a function by name.
    pub fn lookup_function(&self, name: &str) -> Option<(Vec<Type>, Option<Type>, Option<PhaseId>)> {
        self.functions
            .iter()
            .rev()
            .find(|(n, _)| n == name)
            .map(|(_, sig)| sig.clone())
    }

    /// Insert a function signature.
    pub fn insert_function(
        &mut self,
        name: String,
        params: Vec<Type>,
        return_type: Option<Type>,
        phase: Option<PhaseId>,
    ) {
        self.functions.retain(|(n, _)| n != &name);
        self.functions.push((name, (params, return_type, phase)));
    }

    /// Look up a user-defined type.
    pub fn lookup_type(&self, name: &str) -> Option<Type> {
        self.user_types
            .iter()
            .rev()
            .find(|(n, _)| n == name)
            .map(|(_, ty)| ty.clone())
    }

    /// Insert a user-defined type.
    pub fn insert_type(&mut self, name: String, ty: Type) {
        self.user_types.retain(|(n, _)| n != &name);
        self.user_types.push((name, ty));
    }

    /// Look up a generic type parameter.
    pub fn lookup_generic(&self, name: &str) -> Option<Type> {
        self.generics
            .iter()
            .rev()
            .find(|(n, _)| n == name)
            .map(|(_, ty)| ty.clone())
    }

    /// Insert a generic type parameter.
    pub fn insert_generic(&mut self, name: String, ty: Type) {
        self.generics.push((name, ty));
    }

    /// Remove a generic type parameter (used when exiting a scope).
    pub fn remove_generic(&mut self, name: &str) {
        self.generics.retain(|(n, _)| n != name);
    }

    /// Check if a name is a known generic type parameter.
    pub fn is_generic(&self, name: &str) -> bool {
        self.generics.iter().any(|(n, _)| n == name)
    }
}

impl Default for TypeEnv {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_type_names() {
        assert_eq!(Type::I32.name(), "i32");
        assert_eq!(Type::Bool.name(), "bool");
        assert_eq!(Type::Unit.name(), "()");
        assert_eq!(Type::String.name(), "String");
        assert_eq!(Type::Reference(Box::new(Type::I32)).name(), "&i32");
        assert_eq!(
            Type::Tuple(vec![Type::I32, Type::Bool]).name(),
            "(i32, bool)"
        );
    }

    #[test]
    fn test_type_kind() {
        assert_eq!(Type::I32.kind(), TypeKind::Primitive);
        assert_eq!(Type::Named("Foo".into()).kind(), TypeKind::Compound);
        assert_eq!(Type::Reference(Box::new(Type::I32)).kind(), TypeKind::Reference);
        assert_eq!(
            Type::PhaseSpecific(Box::new(Type::I32), PhaseId::Single(0)).kind(),
            TypeKind::FourDimensional
        );
    }

    #[test]
    fn test_is_numeric() {
        assert!(Type::I32.is_numeric());
        assert!(Type::F64.is_numeric());
        assert!(!Type::Bool.is_numeric());
        assert!(!Type::String.is_numeric());
    }

    #[test]
    fn test_phases_overlap() {
        let p0 = PhaseId::Single(0);
        let p1 = PhaseId::Single(1);
        let r01 = PhaseId::Range(0, 1);
        let r12 = PhaseId::Range(1, 2);
        let r23 = PhaseId::Range(2, 3);

        assert!(phases_overlap(&p0, &p0));
        assert!(!phases_overlap(&p0, &p1));
        assert!(phases_overlap(&p0, &r01));
        assert!(!phases_overlap(&p0, &r12));
        // Half-open ranges: Range(0,1)={0}, Range(1,2)={1}, Range(2,3)={2}
        assert!(!phases_overlap(&r01, &r12));
        assert!(!phases_overlap(&r01, &r23));
        assert!(phases_overlap(&r12, &PhaseId::Single(1)));
    }

    #[test]
    fn test_type_env() {
        let mut env = TypeEnv::new();

        env.insert_variable("x".into(), Type::I32, None);
        let binding = env.lookup_variable("x").unwrap();
        assert_eq!(binding.0, Type::I32);
        assert_eq!(binding.1, None);

        // Test shadowing
        env.insert_variable("x".into(), Type::Bool, None);
        let binding = env.lookup_variable("x").unwrap();
        assert_eq!(binding.0, Type::Bool);

        // Test function lookup
        env.insert_function(
            "add".into(),
            vec![Type::I32, Type::I32],
            Some(Type::I32),
            None,
        );
        let (params, ret, phase) = env.lookup_function("add").unwrap();
        assert_eq!(params.len(), 2);
        assert_eq!(ret, Some(Type::I32));
        assert_eq!(phase, None);
    }
}

