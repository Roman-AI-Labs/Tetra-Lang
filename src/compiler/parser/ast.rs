/// Phase identifier
#[derive(Debug, Clone, PartialEq)]
pub enum PhaseId {
    /// Single phase: @Phase(0)
    Single(u32),
    /// Phase range: @Phase(0..2)
    Range(u32, u32),
}

impl PhaseId {
    /// Maximum valid phase number in the system
    pub const MAX_PHASE: u32 = 1023;

    /// Check if this phase (or range) is valid
    pub fn is_valid(&self) -> bool {
        match self {
            PhaseId::Single(n) => *n <= Self::MAX_PHASE,
            PhaseId::Range(start, end) => {
                *start <= Self::MAX_PHASE
                    && *end <= Self::MAX_PHASE
                    && start < end
            }
        }
    }

    /// Check if a phase range has valid semantics (start < end, both within bounds)
    pub fn validate(&self) -> Result<(), String> {
        match self {
            PhaseId::Single(n) => {
                if *n > Self::MAX_PHASE {
                    return Err(format!(
                        "Phase number {} exceeds maximum allowed phase {}",
                        n,
                        Self::MAX_PHASE
                    ));
                }
                Ok(())
            }
            PhaseId::Range(start, end) => {
                if *start > Self::MAX_PHASE {
                    return Err(format!(
                        "Phase range start {} exceeds maximum allowed phase {}",
                        start,
                        Self::MAX_PHASE
                    ));
                }
                if *end > Self::MAX_PHASE {
                    return Err(format!(
                        "Phase range end {} exceeds maximum allowed phase {}",
                        end,
                        Self::MAX_PHASE
                    ));
                }
                if start >= end {
                    return Err(format!(
                        "Phase range start {} must be less than end {}",
                        start,
                        end
                    ));
                }
                Ok(())
            }
        }
    }

    /// Check if a single phase value lies within this phase id (single or range)
    pub fn contains(&self, phase: u32) -> bool {
        match self {
            PhaseId::Single(n) => *n == phase,
            PhaseId::Range(start, end) => phase >= *start && phase < *end,
        }
    }
}

// ============================================================================
// Core AST Infrastructure
// ============================================================================

use crate::compiler::lexer::token::Span;

/// A generic AST node that wraps any AST type with its source span
#[derive(Debug, Clone, PartialEq)]
pub struct Node<T> {
    pub node: T,
    pub span: Span,
}

impl<T> Node<T> {
    pub fn new(node: T, span: Span) -> Self {
        Self { node, span }
    }
}

/// The top-level program
#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub items: Vec<Node<Item>>,
}

/// Visibility modifier
#[derive(Debug, Clone, PartialEq)]
pub enum Visibility {
    Public,
    Private,
}

/// An identifier with its source span
#[derive(Debug, Clone, PartialEq)]
pub struct Ident {
    pub name: String,
    pub span: Span,
}

impl Ident {
    pub fn new(name: String, span: Span) -> Self {
        Self { name, span }
    }
}

// ============================================================================
// Top-Level Items
// ============================================================================

/// A top-level declaration item
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Module(ModuleDecl),
    Import(ImportDecl),
    Fn(FnDecl),
    Struct(StructDecl),
    Enum(EnumDecl),
    Impl(ImplDecl),
    Transition(TransitionDecl),
    Const(ConstDecl),
    Use(UseDecl),
}

/// Module declaration: `module name;`
#[derive(Debug, Clone, PartialEq)]
pub struct ModuleDecl {
    pub name: Ident,
    pub items: Vec<Node<Item>>,
}

/// Import declaration: `import std::network;`
#[derive(Debug, Clone, PartialEq)]
pub struct ImportDecl {
    pub path: Vec<Ident>,
    pub alias: Option<Ident>,
}

/// Use declaration: `use std::phase::{Phase4D};`
#[derive(Debug, Clone, PartialEq)]
pub struct UseDecl {
    pub path: Vec<Ident>,
    pub items: Option<Vec<UseItem>>,
}

/// A single item in a `use` declaration
#[derive(Debug, Clone, PartialEq)]
pub enum UseItem {
    Name(Ident),
    Self_,
    Star,
}

// ============================================================================
// Function Declarations
// ============================================================================

/// Function declaration
#[derive(Debug, Clone, PartialEq)]
pub struct FnDecl {
    pub name: Ident,
    pub generic_params: Vec<Node<GenericParam>>,
    pub params: Vec<Node<Param>>,
    pub return_type: Option<Node<TypeExpr>>,
    pub body: Node<Block>,
    pub visibility: Visibility,
    pub requires: Option<RequiresClause>,
}

/// A generic type parameter, optionally with constraints
#[derive(Debug, Clone, PartialEq)]
pub struct GenericParam {
    pub name: Ident,
    pub constraints: Vec<Node<TypeConstraint>>,
}

/// `requires` clause: `requires Phase4D`
#[derive(Debug, Clone, PartialEq)]
pub struct RequiresClause {
    pub requirements: Vec<Ident>,
}

/// Function parameter
#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    pub name: Ident,
    pub typ: Node<TypeExpr>,
    pub mutable: bool,
}

// ============================================================================
// Struct & Enum Declarations
// ============================================================================

/// Struct declaration, optionally phase-annotated: `struct@Phase(0) Name { ... }`
#[derive(Debug, Clone, PartialEq)]
pub struct StructDecl {
    pub name: Ident,
    pub generic_params: Vec<Node<GenericParam>>,
    pub phase: Option<PhaseId>,
    pub fields: Vec<Node<FieldDecl>>,
    pub visibility: Visibility,
}

/// A struct field
#[derive(Debug, Clone, PartialEq)]
pub struct FieldDecl {
    pub name: Ident,
    pub typ: Node<TypeExpr>,
    pub visibility: Visibility,
}

/// Enum declaration
#[derive(Debug, Clone, PartialEq)]
pub struct EnumDecl {
    pub name: Ident,
    pub generic_params: Vec<Node<GenericParam>>,
    pub variants: Vec<Node<EnumVariant>>,
    pub visibility: Visibility,
}

/// An enum variant
#[derive(Debug, Clone, PartialEq)]
pub enum EnumVariant {
    /// Simple variant: `Red`
    Simple(Ident),
    /// Tuple variant: `Color(u8, u8, u8)`
    Tuple(Ident, Vec<Node<TypeExpr>>),
    /// Struct variant: `Color { r: u8, g: u8, b: u8 }`
    Struct(Ident, Vec<Node<FieldDecl>>),
}

/// Impl block: `impl Trait for Type { ... }` or `impl Type { ... }`
#[derive(Debug, Clone, PartialEq)]
pub struct ImplDecl {
    pub trait_name: Option<Ident>,
    pub type_name: Ident,
    pub items: Vec<Node<ImplItem>>,
}

/// An item inside an impl block
#[derive(Debug, Clone, PartialEq)]
pub enum ImplItem {
    Fn(FnDecl),
    Const(ConstDecl),
}

/// Constant declaration: `const NAME: Type = expr;`
#[derive(Debug, Clone, PartialEq)]
pub struct ConstDecl {
    pub name: Ident,
    pub typ: Option<Node<TypeExpr>>,
    pub value: Node<Expr>,
    pub visibility: Visibility,
}

// ============================================================================
// Transition Declarations
// ============================================================================

/// Phase transition declaration
#[derive(Debug, Clone, PartialEq)]
pub struct TransitionDecl {
    pub name: Ident,
    pub from_phase: PhaseId,
    pub to_phase: PhaseId,
    pub params: Vec<Node<Param>>,
    pub return_type: Option<Node<TypeExpr>>,
    pub body: Node<Block>,
}

// ============================================================================
// Type System
// ============================================================================

/// Type expressions
#[derive(Debug, Clone, PartialEq)]
pub enum TypeExpr {
    /// Named type: `u32`, `String`
    Named(Ident),
    /// Generic type: `Vec<u8>`, `HashMap<K, V>`
    Generic(Box<Node<TypeExpr>>, Vec<Node<TypeExpr>>),
    /// Reference: `&T`
    Reference(Box<Node<TypeExpr>>),
    /// Mutable reference: `&mut T`
    MutReference(Box<Node<TypeExpr>>),
    /// Array type: `[T; N]`
    Array(Box<Node<TypeExpr>>, usize),
    /// Slice type: `[T]`
    Slice(Box<Node<TypeExpr>>),
    /// Tuple type: `(T1, T2, ...)`
    Tuple(Vec<Node<TypeExpr>>),
    /// Function pointer: `fn(T1, T2) -> R`
    Function(Vec<Node<TypeExpr>>, Box<Node<TypeExpr>>),
    /// Constrained generic: `T: Display + Debug`
    ConstrainedGeneric(Box<Node<TypeExpr>>, Vec<Node<TypeConstraint>>),

    // ─── 4D-Specific Type Expressions ───
    /// Phase-specific type: `T@Phase(0)` — a type tagged with a specific phase
    PhaseSpecific(Box<Node<TypeExpr>>, PhaseId),
    /// Superposition type: `Superposition<T1, T2>` — a type existing across phases
    Superposition(Vec<Node<TypeExpr>>),
    /// Folded type: `Folded<T>` — data folded across phase dimensions
    Folded(Box<Node<TypeExpr>>),
    /// Phase map type: `PhaseMap<K, V>` — mapping that varies by phase
    PhaseMap(Box<Node<TypeExpr>>, Box<Node<TypeExpr>>),
    /// Phase-bounded lifetime: `'a@Phase(0..2)`
    PhaseBoundedLifetime(Ident, PhaseId),

    // ─── MultiVector (geometric algebra) ───
    /// MultiVector type: `MultiVector` — a Cl(4,0) multivector (16 f64
    /// components) used as the phase/fold carrier. Distinct from f64/u64;
    /// constructed/operated via the mv_* built-ins. Lower-grade part
    /// (scalar+vector) is the 3D-observable projection; higher grades are
    /// phase-local.
    MultiVector,
}

/// A type constraint on a generic parameter: `T: Display`
#[derive(Debug, Clone, PartialEq)]
pub struct TypeConstraint {
    pub trait_name: Ident,
    pub span: Span,
}

impl TypeConstraint {
    pub fn new(trait_name: Ident, span: Span) -> Self {
        Self { trait_name, span }
    }
}

// ============================================================================
// Statements
// ============================================================================

/// A block of statements
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub stmts: Vec<Node<Stmt>>,
}

/// A statement
#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    /// Expression statement: `expr;`
    Expr(Node<Expr>),
    /// Let statement: `let x = 5;`
    Let(LetStmt),
    /// Return statement: `return expr;`
    Return(Option<Node<Expr>>),
    /// Break statement: `break;`
    Break,
    /// Continue statement: `continue;`
    Continue,
    /// If statement: `if (cond) { ... } else { ... }`
    If(IfStmt),
    /// Loop statement: `loop { ... }`
    Loop(Node<Block>),
    /// While statement: `while (cond) { ... }`
    While(Node<Expr>, Node<Block>),
    /// For statement: `for x in iter { ... }`
    For(Ident, Node<Expr>, Node<Block>),

    // ─── 4D-Specific Statements ───
    /// Phase fold statement: `fold_phase(data, Phase(1, 2));`
    FoldPhase(FoldPhaseStmt),
    /// Phase unfold statement: `let x = unfold_phase(folded_data);`
    UnfoldPhase(UnfoldPhaseStmt),
    /// Jump to phase: `jump@Phase(2);`
    JumpPhase(JumpPhaseStmt),
    /// Continue in phase: `continue@Phase(0);`
    ContinuePhase(ContinuePhaseStmt),
    /// Phase-aware assert: `assert_phase(condition, Phase(0));`
    AssertPhase(AssertPhaseStmt),
}

/// Let statement
#[derive(Debug, Clone, PartialEq)]
pub struct LetStmt {
    pub name: Ident,
    pub typ: Option<Node<TypeExpr>>,
    pub value: Node<Expr>,
    pub mutable: bool,
}

/// If statement
#[derive(Debug, Clone, PartialEq)]
pub struct IfStmt {
    pub condition: Node<Expr>,
    pub then_block: Block,
    pub else_block: Option<Block>,
    pub elifs: Vec<(Node<Expr>, Block)>,
}

// ─── 4D-Specific Statement Types ───

/// Folding a value into a phase: `fold_phase(data, Phase(0..2));`
#[derive(Debug, Clone, PartialEq)]
pub struct FoldPhaseStmt {
    pub source: Node<Expr>,
    pub target_phase: PhaseId,
}

/// Unfolding a value from a phase: `let x = unfold_phase(folded);`
#[derive(Debug, Clone, PartialEq)]
pub struct UnfoldPhaseStmt {
    pub folded_expr: Node<Expr>,
    pub target_var: Option<Ident>,
}

/// Jump to a specific phase during execution
#[derive(Debug, Clone, PartialEq)]
pub struct JumpPhaseStmt {
    pub target_phase: PhaseId,
    pub condition: Option<Node<Expr>>,
}

/// Continue in a specific phase: `continue@Phase(0);`
#[derive(Debug, Clone, PartialEq)]
pub struct ContinuePhaseStmt {
    pub target_phase: PhaseId,
}

/// Assert that execution is in a specific phase
#[derive(Debug, Clone, PartialEq)]
pub struct AssertPhaseStmt {
    pub condition: Node<Expr>,
    pub expected_phase: PhaseId,
}

// ============================================================================
// Expressions
// ============================================================================

/// An expression
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    // ─── Literals ───
    Literal(Literal),

    // ─── Names & Access ───
    /// Identifier: `x`, `my_var`
    Ident(Ident),
    /// Qualified path: `Enum::Variant`, `module::item`
    Path(Vec<Ident>),
    /// Field access: `expr.field`
    FieldAccess(Box<Node<Expr>>, Ident),
    /// Tuple field access: `expr.0`, `expr.1`
    TupleFieldAccess(Box<Node<Expr>>, usize),
    /// Array/slice indexing: `expr[index]`
    Index(Box<Node<Expr>>, Box<Node<Expr>>),

    // ─── Operators ───
    /// Unary operation: `!expr`, `-expr`
    Unary(UnOp, Box<Node<Expr>>),
    /// Binary operation: `a + b`, `a < b`
    Binary(BinOp, Box<Node<Expr>>, Box<Node<Expr>>),

    // ─── Control Flow ───
    /// If expression: `if (cond) { a } else { b }`
    IfExpr(IfExpr),
    /// Match expression: `match (expr) { pat => expr, ... }`
    Match(MatchExpr),

    // ─── Constructs ───
    /// Tuple literal: `(a, b, c)`
    Tuple(Vec<Node<Expr>>),
    /// Array literal: `[a, b, c]`
    Array(Vec<Node<Expr>>),
    /// Block expression: `{ ... }`
    Block(Node<Block>),
    /// Closure: `|x, y| x + y`
    Closure(ClosureExpr),
    /// Struct literal: `Point { x: 1, y: 2 }`
    StructLiteral(StructLiteralExpr),
    /// Enum struct-variant literal: `Shape::Rect { w: 6, h: 7 }`
    EnumStructLiteral(EnumStructLiteralExpr),

    // ─── Calls & Methods ───
    /// Function call: `func(args)`
    Call(CallExpr),
    /// Method call: `obj.method(args)`
    MethodCall(Box<Node<Expr>>, Ident, Vec<Node<Expr>>),

    // ─── 4D-Specific Expressions ───
    /// Superposition expression: `superpose { expr1, expr2, ... }`
    Superpose(SuperposeExpr),
    /// Phase-labeled superposition: `superpose { Phase(0): expr1, Phase(1): expr2 }`
    SuperposeLabeled(SuperposeLabeledExpr),
    /// Phase fold expression (value form): `fold(data, Phase(0..2))`
    Fold(FoldExpr),
    /// Phase unfold expression (value form): `unfold(folded_data)`
    Unfold(UnfoldExpr),
    /// Phase transition in expression: `expr ->@Phase(1)`
    TransitionExpr(TransitionExpr),
    /// Phase query: `current_phase()`
    CurrentPhase,
}

/// A literal value
#[derive(Debug, Clone, PartialEq)]
pub enum Literal {
    Integer(u64),
    Float(f64),
    String(String),
    Char(char),
    Boolean(bool),
    Unit,
}

/// Binary operators
#[derive(Debug, Clone, PartialEq)]
pub enum BinOp {
    // Arithmetic
    Add,    // +
    Sub,    // -
    Mul,    // *
    Div,    // /
    Rem,    // %

    // Comparison
    Eq,     // ==
    // Assignment
    Assign, // =
    Ne,     // !=
    Lt,     // <
    Le,     // <=
    Gt,     // >
    Ge,     // >=

    // Logical
    And,    // &&
    Or,     // ||
}

/// Unary operators
#[derive(Debug, Clone, PartialEq)]
pub enum UnOp {
    Not,    // !
    Neg,    // -
}

/// Function call expression
#[derive(Debug, Clone, PartialEq)]
pub struct CallExpr {
    pub function: Box<Node<Expr>>,
    pub args: Vec<Node<Expr>>,
}

/// If expression (ternary-like)
#[derive(Debug, Clone, PartialEq)]
pub struct IfExpr {
    pub condition: Box<Node<Expr>>,
    pub then_expr: Box<Node<Expr>>,
    pub else_expr: Box<Node<Expr>>,
}

/// Match expression
#[derive(Debug, Clone, PartialEq)]
pub struct MatchExpr {
    pub expr: Box<Node<Expr>>,
    pub arms: Vec<MatchArm>,
}

/// A match arm: `pattern [if guard] => body`
#[derive(Debug, Clone, PartialEq)]
pub struct MatchArm {
    pub pattern: Node<Pattern>,
    pub guard: Option<Node<Expr>>,
    pub body: Node<Expr>,
}

/// A pattern for match expressions
#[derive(Debug, Clone, PartialEq)]
pub enum Pattern {
    /// Identifier pattern (binding): `x`
    Ident(Ident),
    /// Literal pattern: `42`, `"hello"`
    Literal(Literal),
    /// Wildcard: `_`
    Wildcard,
    /// Tuple pattern: `(a, b, c)`
    Tuple(Vec<Node<Pattern>>),
    /// Array pattern: `[a, b, ..rest]`
    Array(Vec<Node<Pattern>>),
    /// Struct pattern: `Point { x, y }`
    Struct(Ident, Vec<(Ident, Option<Node<Pattern>>)>),
    /// Enum struct-variant pattern: `Shape::Rect { w, h }`
    EnumStructVariant {
        enum_name: Option<Ident>,
        variant: Ident,
        fields: Vec<(Ident, Option<Node<Pattern>>)>,
    },
    /// Enum variant pattern: `Color::Red` or `Shape::Circle(r)`
    EnumVariant {
        enum_name: Option<Ident>,
        variant: Ident,
        fields: Vec<Node<Pattern>>,
    },
    /// Or pattern: `A | B`
    Or(Vec<Node<Pattern>>),
}

/// Closure expression: `|x, y| body`
#[derive(Debug, Clone, PartialEq)]
pub struct ClosureExpr {
    pub params: Vec<Ident>,
    /// Optional type annotations parallel to `params`.
    pub param_types: Vec<Option<Node<TypeExpr>>>,
    pub body: Box<Node<Expr>>,
}

/// Struct literal expression: `Point { x: 1, y: 2 }`
#[derive(Debug, Clone, PartialEq)]
pub struct StructLiteralExpr {
    pub name: Ident,
    pub fields: Vec<(Ident, Node<Expr>)>,
}

/// Enum struct-variant literal expression: `Shape::Rect { w: 6, h: 7 }`
#[derive(Debug, Clone, PartialEq)]
pub struct EnumStructLiteralExpr {
    pub enum_name: Ident,
    pub variant: Ident,
    pub fields: Vec<(Ident, Node<Expr>)>,
}

// ─── 4D-Specific Expression Types ───

/// Superposition expression (unnamed phases): `superpose { expr1, expr2, expr3 }`
#[derive(Debug, Clone, PartialEq)]
pub struct SuperposeExpr {
    pub expressions: Vec<Node<Expr>>,
}

/// Phase-labeled superposition: `superpose { Phase(0): encrypt(data), Phase(1): compress(data) }`
#[derive(Debug, Clone, PartialEq)]
pub struct SuperposeLabeledExpr {
    pub branches: Vec<(PhaseId, Node<Expr>)>,
}

/// Fold expression (value form): `fold(data, Phase(0..2))`
#[derive(Debug, Clone, PartialEq)]
pub struct FoldExpr {
    pub data: Box<Node<Expr>>,
    pub target_phase: PhaseId,
}

/// Unfold expression (value form): `unfold(folded_data)`
#[derive(Debug, Clone, PartialEq)]
pub struct UnfoldExpr {
    pub folded_data: Box<Node<Expr>>,
}

/// Phase transition in expression: `expr ->@Phase(1)`
#[derive(Debug, Clone, PartialEq)]
pub struct TransitionExpr {
    pub expr: Box<Node<Expr>>,
    pub target_phase: PhaseId,
}

