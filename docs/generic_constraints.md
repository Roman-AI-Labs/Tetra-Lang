# Extended Generic Type Constraint Parsing

## Overview

The Tetra parser now fully supports parsing generic type constraints, allowing developers to specify trait bounds on generic type parameters in functions, structs, and implementations.

## Syntax

### Single Constraint

```tetra
fn to_string<T: Display>(value: T) -> String {
    format!("{}", value)
}
```

### Multiple Constraints

```tetra
fn debug_display<T: Display + Debug>(value: T) -> String {
    format!("{:?}", value)
}
```

### Multiple Generic Parameters with Constraints

```tetra
fn process<T: Display, U: Clone + Debug>(t: T, u: U) -> String {
    format!("{} {:?}", t, u)
}
```

### Structs with Constrained Generics

```tetra
struct Wrapper<T: Clone> {
    value: T,
}
```

### Implementations with Constrained Generics

```tetra
impl<T: Display> Wrapper<T> {
    fn to_string(&self) -> String {
        format!("{}", self.value)
    }
}
```

## Implementation Details

The AST has been extended with a `ConstrainedGeneric` variant in the `TypeExpr` enum:

```rust
pub enum TypeExpr {
    // ... other variants
    /// Constrained generic type (e.g., T: Display, U: Clone + Send)
    ConstrainedGeneric(Box<Node<TypeExpr>>, Vec<Node<TypeConstraint>>),
}
```

The `TypeConstraint` struct represents individual trait bounds:

```rust
pub struct TypeConstraint {
    pub trait_name: Ident,
    pub span: Span,
}
```

## Parser Implementation

The parser now handles constrained generics in two places:

1. **`parse_generic_params`**: Parses generic type parameters with their constraints in function and struct declarations
2. **`parse_type`**: Handles type constraints in type expressions, creating `ConstrainedGeneric` nodes when constraints are found

## Examples

See `examples/constrained_generics.tetra` for comprehensive examples of the constrained generic syntax.