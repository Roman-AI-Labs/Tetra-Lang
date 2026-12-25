//! Tetra Intermediate Representation (IR).
//!
//! A structured, backend-neutral representation lowered from the parser AST.
//! The existing Rust backend remains the default; this IR is the foundation
//! for optional backends (including the experimental LLVM emitter) and for
//! semantic/optimisation passes.

pub mod interp;
pub mod optimize;

use crate::compiler::parser::ast::{self, BinOp as AstBinOp, PhaseId, UnOp as AstUnOp};

// ============================================================================
// Types
// ============================================================================

#[derive(Debug, Clone, PartialEq)]
pub enum IrType {
    Unit,
    Bool,
    Int { signed: bool, bits: u16 },
    Float { bits: u16 },
    Char,
    String,
    Named(String),
    Generic { name: String, args: Vec<IrType> },
    Reference { inner: Box<IrType>, mutable: bool },
    Array { inner: Box<IrType>, len: usize },
    Slice(Box<IrType>),
    Tuple(Vec<IrType>),
    Function { params: Vec<IrType>, ret: Box<IrType> },
    Phase { inner: Box<IrType>, phase: PhaseId },
    Folded(Box<IrType>),
    Superposition(Vec<IrType>),
    PhaseMap { key: Box<IrType>, value: Box<IrType> },
    MultiVector,
}

#[derive(Debug, Clone, PartialEq)]
pub enum IrLiteral {
    Integer(u64),
    Float(f64),
    String(String),
    Char(char),
    Bool(bool),
    Unit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IrUnOp {
    Not,
    Neg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IrBinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
    Assign,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemorySpace {
    PhaseLocal,
    Shared,
    Heap,
}

// ============================================================================
// Program / declarations
// ============================================================================

#[derive(Debug, Clone, PartialEq)]
pub struct IrProgram {
    pub functions: Vec<IrFunction>,
    pub methods: Vec<IrMethod>,
    pub structs: Vec<IrStruct>,
    pub enums: Vec<IrEnum>,
    pub constants: Vec<IrConst>,
    pub transitions: Vec<IrTransition>,
    pub imports: Vec<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IrParam {
    pub name: String,
    pub ty: IrType,
    pub mutable: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IrMethod {
    pub type_name: String,
    pub function: IrFunction,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IrFunction {
    pub name: String,
    pub generic_params: Vec<String>,
    pub params: Vec<IrParam>,
    pub return_type: IrType,
    pub requires: Vec<String>,
    pub phase: Option<PhaseId>,
    pub body: Vec<IrStmt>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IrStruct {
    pub name: String,
    pub phase: Option<PhaseId>,
    pub fields: Vec<(String, IrType)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IrEnum {
    pub name: String,
    pub variants: Vec<IrEnumVariant>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum IrEnumVariant {
    Unit(String),
    Tuple(String, Vec<IrType>),
    Struct(String, Vec<(String, IrType)>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct IrConst {
    pub name: String,
    pub ty: Option<IrType>,
    pub value: IrExpr,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IrTransition {
    pub name: String,
    pub from_phase: PhaseId,
    pub to_phase: PhaseId,
    pub params: Vec<IrParam>,
    pub return_type: IrType,
    pub body: Vec<IrStmt>,
}

// ============================================================================
// Statements
// ============================================================================

#[derive(Debug, Clone, PartialEq)]
pub enum IrStmt {
    Let {
        name: String,
        mutable: bool,
        ty: Option<IrType>,
        value: IrExpr,
    },
    Assign {
        target: IrExpr,
        value: IrExpr,
    },
    Expr(IrExpr),
    Return(Option<IrExpr>),
    Break,
    Continue,
    If {
        condition: IrExpr,
        then_branch: Vec<IrStmt>,
        else_branch: Vec<IrStmt>,
    },
    While {
        condition: IrExpr,
        body: Vec<IrStmt>,
    },
    Loop(Vec<IrStmt>),
    For {
        var: String,
        iter: IrExpr,
        body: Vec<IrStmt>,
    },
    FoldPhase {
        source: IrExpr,
        target_phase: PhaseId,
    },
    UnfoldPhase {
        folded: IrExpr,
        target: Option<String>,
    },
    JumpPhase {
        target_phase: PhaseId,
        condition: Option<IrExpr>,
    },
    ContinuePhase {
        target_phase: PhaseId,
    },
    AssertPhase {
        condition: IrExpr,
        expected_phase: PhaseId,
    },
}

// ============================================================================
// Expressions
// ============================================================================

#[derive(Debug, Clone, PartialEq)]
pub enum IrExpr {
    Literal(IrLiteral),
    Variable(String),
    Path(Vec<String>),
    Unary {
        op: IrUnOp,
        expr: Box<IrExpr>,
    },
    Binary {
        op: IrBinOp,
        left: Box<IrExpr>,
        right: Box<IrExpr>,
    },
    Call {
        function: Box<IrExpr>,
        args: Vec<IrExpr>,
    },
    MethodCall {
        receiver: Box<IrExpr>,
        method: String,
        args: Vec<IrExpr>,
    },
    FieldAccess {
        object: Box<IrExpr>,
        field: String,
    },
    TupleFieldAccess {
        object: Box<IrExpr>,
        index: usize,
    },
    Index {
        object: Box<IrExpr>,
        index: Box<IrExpr>,
    },
    If {
        condition: Box<IrExpr>,
        then_expr: Box<IrExpr>,
        else_expr: Box<IrExpr>,
    },
    Match {
        expr: Box<IrExpr>,
        arms: Vec<IrMatchArm>,
    },
    Tuple(Vec<IrExpr>),
    Array(Vec<IrExpr>),
    Block(Vec<IrStmt>),
    Closure {
        params: Vec<String>,
        param_types: Vec<Option<IrType>>,
        body: Box<IrExpr>,
    },
    StructLiteral {
        name: String,
        fields: Vec<(String, IrExpr)>,
    },
    EnumStructLiteral {
        enum_name: String,
        variant: String,
        fields: Vec<(String, IrExpr)>,
    },
    Superpose {
        /// `None` label means an unlabeled branch.
        branches: Vec<(Option<PhaseId>, IrExpr)>,
    },
    Fold {
        value: Box<IrExpr>,
        target_phase: Option<PhaseId>,
        key: Option<Box<IrExpr>>,
    },
    Unfold {
        folded: Box<IrExpr>,
        key: Option<Box<IrExpr>>,
    },
    Transition {
        value: Box<IrExpr>,
        target_phase: PhaseId,
    },
    /// `phase_transition(expr)`: transition to a (possibly dynamic) phase and
    /// return the previous phase id.
    PhaseTransition {
        target_phase: Option<PhaseId>,
        target: Box<IrExpr>,
    },
    CurrentPhase,
    MemoryRead {
        space: MemorySpace,
        address: Box<IrExpr>,
    },
    MemoryWrite {
        space: MemorySpace,
        address: Box<IrExpr>,
        value: Box<IrExpr>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct IrMatchArm {
    pub pattern: IrPattern,
    pub guard: Option<IrExpr>,
    pub body: IrExpr,
}

#[derive(Debug, Clone, PartialEq)]
pub enum IrPattern {
    Ident(String),
    Literal(IrLiteral),
    Wildcard,
    Tuple(Vec<IrPattern>),
    Array(Vec<IrPattern>),
    Struct(String, Vec<(String, Option<IrPattern>)>),
    EnumStructVariant {
        enum_name: Option<String>,
        variant: String,
        fields: Vec<(String, Option<IrPattern>)>,
    },
    EnumVariant {
        enum_name: Option<String>,
        variant: String,
        fields: Vec<IrPattern>,
    },
    Or(Vec<IrPattern>),
}

// ============================================================================
// Lowering: AST -> IR
// ============================================================================

pub fn lower_program(program: &ast::Program) -> IrProgram {
    let mut lowerer = Lowerer::default();
    lowerer.program(program)
}

#[derive(Default)]
struct Lowerer;

impl Lowerer {
    fn program(&mut self, program: &ast::Program) -> IrProgram {
        let mut out = IrProgram {
            functions: Vec::new(),
            methods: Vec::new(),
            structs: Vec::new(),
            enums: Vec::new(),
            constants: Vec::new(),
            transitions: Vec::new(),
            imports: Vec::new(),
        };
        self.lower_items(&program.items, &mut out);
        out
    }

    fn lower_items(&mut self, items: &[ast::Node<ast::Item>], out: &mut IrProgram) {
        for item in items {
            match &item.node {
                ast::Item::Module(module) => self.lower_items(&module.items, out),
                ast::Item::Import(import) => {
                    out.imports
                        .push(import.path.iter().map(|i| i.name.clone()).collect());
                }
                ast::Item::Use(_) => {}
                ast::Item::Fn(f) => out.functions.push(self.function(f)),
                ast::Item::Struct(s) => out.structs.push(IrStruct {
                    name: s.name.name.clone(),
                    phase: s.phase.clone(),
                    fields: s
                        .fields
                        .iter()
                        .map(|f| (f.node.name.name.clone(), lower_type(&f.node.typ.node)))
                        .collect(),
                }),
                ast::Item::Enum(e) => out.enums.push(IrEnum {
                    name: e.name.name.clone(),
                    variants: e
                        .variants
                        .iter()
                        .map(|v| match &v.node {
                            ast::EnumVariant::Simple(id) => IrEnumVariant::Unit(id.name.clone()),
                            ast::EnumVariant::Tuple(id, tys) => IrEnumVariant::Tuple(
                                id.name.clone(),
                                tys.iter().map(|t| lower_type(&t.node)).collect(),
                            ),
                            ast::EnumVariant::Struct(id, fields) => IrEnumVariant::Struct(
                                id.name.clone(),
                                fields
                                    .iter()
                                    .map(|f| {
                                        (f.node.name.name.clone(), lower_type(&f.node.typ.node))
                                    })
                                    .collect(),
                            ),
                        })
                        .collect(),
                }),
                ast::Item::Const(c) => out.constants.push(IrConst {
                    name: c.name.name.clone(),
                    ty: c.typ.as_ref().map(|t| lower_type(&t.node)),
                    value: lower_expr(&c.value.node),
                }),
                ast::Item::Transition(t) => out.transitions.push(IrTransition {
                    name: t.name.name.clone(),
                    from_phase: t.from_phase.clone(),
                    to_phase: t.to_phase.clone(),
                    params: t
                        .params
                        .iter()
                        .map(|p| IrParam {
                            name: p.node.name.name.clone(),
                            ty: lower_type(&p.node.typ.node),
                            mutable: p.node.mutable,
                        })
                        .collect(),
                    return_type: t
                        .return_type
                        .as_ref()
                        .map(|t| lower_type(&t.node))
                        .unwrap_or(IrType::Unit),
                    body: lower_block(&t.body.node),
                }),
                ast::Item::Impl(impl_decl) => {
                    for entry in &impl_decl.items {
                        match &entry.node {
                            ast::ImplItem::Fn(f) => out.methods.push(IrMethod {
                                type_name: impl_decl.type_name.name.clone(),
                                function: self.function(f),
                            }),
                            ast::ImplItem::Const(c) => out.constants.push(IrConst {
                                name: c.name.name.clone(),
                                ty: c.typ.as_ref().map(|t| lower_type(&t.node)),
                                value: lower_expr(&c.value.node),
                            }),
                        }
                    }
                }
            }
        }
    }

    fn function(&mut self, f: &ast::FnDecl) -> IrFunction {
        IrFunction {
            name: f.name.name.clone(),
            generic_params: f
                .generic_params
                .iter()
                .map(|g| g.node.name.name.clone())
                .collect(),
            params: f
                .params
                .iter()
                .map(|p| IrParam {
                    name: p.node.name.name.clone(),
                    ty: lower_type(&p.node.typ.node),
                    mutable: p.node.mutable,
                })
                .collect(),
            return_type: f
                .return_type
                .as_ref()
                .map(|t| lower_type(&t.node))
                .unwrap_or(IrType::Unit),
            requires: f
                .requires
                .as_ref()
                .map(|r| r.requirements.iter().map(|i| i.name.clone()).collect())
                .unwrap_or_default(),
            phase: None,
            body: lower_block(&f.body.node),
        }
    }
}

fn lower_type(ty: &ast::TypeExpr) -> IrType {
    match ty {
        ast::TypeExpr::Named(id) => match id.name.as_str() {
            "u8" => IrType::Int { signed: false, bits: 8 },
            "u16" => IrType::Int { signed: false, bits: 16 },
            "u32" => IrType::Int { signed: false, bits: 32 },
            "u64" | "usize" => IrType::Int { signed: false, bits: 64 },
            "i8" => IrType::Int { signed: true, bits: 8 },
            "i16" => IrType::Int { signed: true, bits: 16 },
            "i32" => IrType::Int { signed: true, bits: 32 },
            "i64" | "isize" => IrType::Int { signed: true, bits: 64 },
            "f32" => IrType::Float { bits: 32 },
            "f64" => IrType::Float { bits: 64 },
            "bool" => IrType::Bool,
            "char" => IrType::Char,
            "String" | "str" => IrType::String,
            "()" => IrType::Unit,
            _ => IrType::Named(id.name.clone()),
        },
        ast::TypeExpr::Generic(base, args) => IrType::Generic {
            name: match &base.node {
                ast::TypeExpr::Named(id) => id.name.clone(),
                other => format!("{:?}", other),
            },
            args: args.iter().map(|a| lower_type(&a.node)).collect(),
        },
        ast::TypeExpr::Reference(inner) => IrType::Reference {
            inner: Box::new(lower_type(&inner.node)),
            mutable: false,
        },
        ast::TypeExpr::MutReference(inner) => IrType::Reference {
            inner: Box::new(lower_type(&inner.node)),
            mutable: true,
        },
        ast::TypeExpr::Array(inner, len) => IrType::Array {
            inner: Box::new(lower_type(&inner.node)),
            len: *len,
        },
        ast::TypeExpr::Slice(inner) => IrType::Slice(Box::new(lower_type(&inner.node))),
        ast::TypeExpr::Tuple(items) => {
            IrType::Tuple(items.iter().map(|i| lower_type(&i.node)).collect())
        }
        ast::TypeExpr::Function(params, ret) => IrType::Function {
            params: params.iter().map(|p| lower_type(&p.node)).collect(),
            ret: Box::new(lower_type(&ret.node)),
        },
        ast::TypeExpr::ConstrainedGeneric(inner, _) => lower_type(&inner.node),
        ast::TypeExpr::PhaseSpecific(inner, phase) => IrType::Phase {
            inner: Box::new(lower_type(&inner.node)),
            phase: phase.clone(),
        },
        ast::TypeExpr::Superposition(items) => {
            IrType::Superposition(items.iter().map(|i| lower_type(&i.node)).collect())
        }
        ast::TypeExpr::Folded(inner) => IrType::Folded(Box::new(lower_type(&inner.node))),
        ast::TypeExpr::PhaseMap(k, v) => IrType::PhaseMap {
            key: Box::new(lower_type(&k.node)),
            value: Box::new(lower_type(&v.node)),
        },
        ast::TypeExpr::PhaseBoundedLifetime(_, phase) => IrType::Phase {
            inner: Box::new(IrType::Unit),
            phase: phase.clone(),
        },
        ast::TypeExpr::MultiVector => IrType::MultiVector,
    }
}

fn lower_block(block: &ast::Block) -> Vec<IrStmt> {
    block.stmts.iter().map(|s| lower_stmt(&s.node)).collect()
}

fn lower_stmt(stmt: &ast::Stmt) -> IrStmt {
    match stmt {
        ast::Stmt::Expr(expr) => match &expr.node {
            ast::Expr::Binary(AstBinOp::Assign, lhs, rhs) => IrStmt::Assign {
                target: lower_expr(&lhs.node),
                value: lower_expr(&rhs.node),
            },
            _ => IrStmt::Expr(lower_expr(&expr.node)),
        },
        ast::Stmt::Let(l) => IrStmt::Let {
            name: l.name.name.clone(),
            mutable: l.mutable,
            ty: l.typ.as_ref().map(|t| lower_type(&t.node)),
            value: lower_expr(&l.value.node),
        },
        ast::Stmt::Return(expr) => IrStmt::Return(expr.as_ref().map(|e| lower_expr(&e.node))),
        ast::Stmt::Break => IrStmt::Break,
        ast::Stmt::Continue => IrStmt::Continue,
        ast::Stmt::If(if_stmt) => {
            let mut else_branch = if_stmt
                .else_block
                .as_ref()
                .map(lower_block)
                .unwrap_or_default();
            // Flatten else-if chains into nested ifs in the else branch.
            for (cond, block) in if_stmt.elifs.iter().rev() {
                else_branch = vec![IrStmt::If {
                    condition: lower_expr(&cond.node),
                    then_branch: lower_block(block),
                    else_branch,
                }];
            }
            IrStmt::If {
                condition: lower_expr(&if_stmt.condition.node),
                then_branch: lower_block(&if_stmt.then_block),
                else_branch,
            }
        }
        ast::Stmt::Loop(block) => IrStmt::Loop(lower_block(&block.node)),
        ast::Stmt::While(cond, block) => IrStmt::While {
            condition: lower_expr(&cond.node),
            body: lower_block(&block.node),
        },
        ast::Stmt::For(var, iter, block) => IrStmt::For {
            var: var.name.clone(),
            iter: lower_expr(&iter.node),
            body: lower_block(&block.node),
        },
        ast::Stmt::FoldPhase(f) => IrStmt::FoldPhase {
            source: lower_expr(&f.source.node),
            target_phase: f.target_phase.clone(),
        },
        ast::Stmt::UnfoldPhase(u) => IrStmt::UnfoldPhase {
            folded: lower_expr(&u.folded_expr.node),
            target: u.target_var.as_ref().map(|i| i.name.clone()),
        },
        ast::Stmt::JumpPhase(j) => IrStmt::JumpPhase {
            target_phase: j.target_phase.clone(),
            condition: j.condition.as_ref().map(|c| lower_expr(&c.node)),
        },
        ast::Stmt::ContinuePhase(c) => IrStmt::ContinuePhase {
            target_phase: c.target_phase.clone(),
        },
        ast::Stmt::AssertPhase(a) => IrStmt::AssertPhase {
            condition: lower_expr(&a.condition.node),
            expected_phase: a.expected_phase.clone(),
        },
    }
}

fn lower_literal(lit: &ast::Literal) -> IrLiteral {
    match lit {
        ast::Literal::Integer(v) => IrLiteral::Integer(*v),
        ast::Literal::Float(v) => IrLiteral::Float(*v),
        ast::Literal::String(v) => IrLiteral::String(v.clone()),
        ast::Literal::Char(v) => IrLiteral::Char(*v),
        ast::Literal::Boolean(v) => IrLiteral::Bool(*v),
        ast::Literal::Unit => IrLiteral::Unit,
    }
}

fn lower_binop(op: &AstBinOp) -> IrBinOp {
    match op {
        AstBinOp::Add => IrBinOp::Add,
        AstBinOp::Sub => IrBinOp::Sub,
        AstBinOp::Mul => IrBinOp::Mul,
        AstBinOp::Div => IrBinOp::Div,
        AstBinOp::Rem => IrBinOp::Rem,
        AstBinOp::Eq => IrBinOp::Eq,
        AstBinOp::Assign => IrBinOp::Assign,
        AstBinOp::Ne => IrBinOp::Ne,
        AstBinOp::Lt => IrBinOp::Lt,
        AstBinOp::Le => IrBinOp::Le,
        AstBinOp::Gt => IrBinOp::Gt,
        AstBinOp::Ge => IrBinOp::Ge,
        AstBinOp::And => IrBinOp::And,
        AstBinOp::Or => IrBinOp::Or,
    }
}

fn lower_expr(expr: &ast::Expr) -> IrExpr {
    match expr {
        ast::Expr::Literal(lit) => IrExpr::Literal(lower_literal(lit)),
        ast::Expr::Ident(id) => IrExpr::Variable(id.name.clone()),
        ast::Expr::Path(path) => {
            IrExpr::Path(path.iter().map(|i| i.name.clone()).collect())
        }
        ast::Expr::FieldAccess(obj, field) => IrExpr::FieldAccess {
            object: Box::new(lower_expr(&obj.node)),
            field: field.name.clone(),
        },
        ast::Expr::TupleFieldAccess(obj, idx) => IrExpr::TupleFieldAccess {
            object: Box::new(lower_expr(&obj.node)),
            index: *idx,
        },
        ast::Expr::Index(obj, idx) => IrExpr::Index {
            object: Box::new(lower_expr(&obj.node)),
            index: Box::new(lower_expr(&idx.node)),
        },
        ast::Expr::Unary(op, inner) => IrExpr::Unary {
            op: match op {
                AstUnOp::Not => IrUnOp::Not,
                AstUnOp::Neg => IrUnOp::Neg,
            },
            expr: Box::new(lower_expr(&inner.node)),
        },
        ast::Expr::Binary(op, left, right) => IrExpr::Binary {
            op: lower_binop(op),
            left: Box::new(lower_expr(&left.node)),
            right: Box::new(lower_expr(&right.node)),
        },
        ast::Expr::IfExpr(if_expr) => IrExpr::If {
            condition: Box::new(lower_expr(&if_expr.condition.node)),
            then_expr: Box::new(lower_expr(&if_expr.then_expr.node)),
            else_expr: Box::new(lower_expr(&if_expr.else_expr.node)),
        },
        ast::Expr::Match(m) => IrExpr::Match {
            expr: Box::new(lower_expr(&m.expr.node)),
            arms: m
                .arms
                .iter()
                .map(|arm| IrMatchArm {
                    pattern: lower_pattern(&arm.pattern.node),
                    guard: arm.guard.as_ref().map(|g| lower_expr(&g.node)),
                    body: lower_expr(&arm.body.node),
                })
                .collect(),
        },
        ast::Expr::Tuple(items) => {
            IrExpr::Tuple(items.iter().map(|i| lower_expr(&i.node)).collect())
        }
        ast::Expr::Array(items) => {
            IrExpr::Array(items.iter().map(|i| lower_expr(&i.node)).collect())
        }
        ast::Expr::Block(block) => IrExpr::Block(lower_block(&block.node)),
        ast::Expr::Closure(c) => IrExpr::Closure {
            params: c.params.iter().map(|p| p.name.clone()).collect(),
            param_types: c
                .param_types
                .iter()
                .map(|t| t.as_ref().map(|t| lower_type(&t.node)))
                .collect(),
            body: Box::new(lower_expr(&c.body.node)),
        },
        ast::Expr::StructLiteral(s) => IrExpr::StructLiteral {
            name: s.name.name.clone(),
            fields: s
                .fields
                .iter()
                .map(|(name, value)| (name.name.clone(), lower_expr(&value.node)))
                .collect(),
        },
        ast::Expr::EnumStructLiteral(s) => IrExpr::EnumStructLiteral {
            enum_name: s.enum_name.name.clone(),
            variant: s.variant.name.clone(),
            fields: s
                .fields
                .iter()
                .map(|(name, value)| (name.name.clone(), lower_expr(&value.node)))
                .collect(),
        },
        ast::Expr::Call(call) => lower_call(call),
        ast::Expr::MethodCall(obj, method, args) => IrExpr::MethodCall {
            receiver: Box::new(lower_expr(&obj.node)),
            method: method.name.clone(),
            args: args.iter().map(|a| lower_expr(&a.node)).collect(),
        },
        ast::Expr::Superpose(s) => IrExpr::Superpose {
            branches: s
                .expressions
                .iter()
                .map(|e| (None, lower_expr(&e.node)))
                .collect(),
        },
        ast::Expr::SuperposeLabeled(s) => IrExpr::Superpose {
            branches: s
                .branches
                .iter()
                .map(|(phase, e)| (Some(phase.clone()), lower_expr(&e.node)))
                .collect(),
        },
        ast::Expr::Fold(f) => IrExpr::Fold {
            value: Box::new(lower_expr(&f.data.node)),
            target_phase: Some(f.target_phase.clone()),
            key: None,
        },
        ast::Expr::Unfold(u) => IrExpr::Unfold {
            folded: Box::new(lower_expr(&u.folded_data.node)),
            key: None,
        },
        ast::Expr::TransitionExpr(t) => IrExpr::Transition {
            value: Box::new(lower_expr(&t.expr.node)),
            target_phase: t.target_phase.clone(),
        },
        ast::Expr::CurrentPhase => IrExpr::CurrentPhase,
    }
}

fn lower_call(call: &ast::CallExpr) -> IrExpr {
    if let ast::Expr::Ident(id) = &call.function.node {
        let name = id.name.as_str();
        let args: Vec<IrExpr> = call.args.iter().map(|a| lower_expr(&a.node)).collect();
        match name {
            "phase_read" if args.len() == 1 => {
                return IrExpr::MemoryRead {
                    space: MemorySpace::PhaseLocal,
                    address: Box::new(args.into_iter().next().unwrap()),
                };
            }
            "phase_write" if args.len() == 2 => {
                let mut it = args.into_iter();
                return IrExpr::MemoryWrite {
                    space: MemorySpace::PhaseLocal,
                    address: Box::new(it.next().unwrap()),
                    value: Box::new(it.next().unwrap()),
                };
            }
            "fold_scalar" | "fold_mv" if args.len() == 2 => {
                let mut it = args.into_iter();
                let value = it.next().unwrap();
                let key = it.next().unwrap();
                return IrExpr::Fold {
                    value: Box::new(value),
                    target_phase: None,
                    key: Some(Box::new(key)),
                };
            }
            "unfold_scalar" | "unfold_mv" if args.len() == 2 => {
                let mut it = args.into_iter();
                let folded = it.next().unwrap();
                let key = it.next().unwrap();
                return IrExpr::Unfold {
                    folded: Box::new(folded),
                    key: Some(Box::new(key)),
                };
            }
            "phase_transition" if args.len() == 1 => {
                let target = args.into_iter().next().unwrap();
                let literal_phase = match &target {
                    IrExpr::Literal(IrLiteral::Integer(n)) if *n <= u32::MAX as u64 => {
                        Some(PhaseId::Single(*n as u32))
                    }
                    _ => None,
                };
                return IrExpr::PhaseTransition {
                    target_phase: literal_phase,
                    target: Box::new(target),
                };
            }
            "phase_get" if args.is_empty() => {
                return IrExpr::CurrentPhase;
            }
            _ => {
                return IrExpr::Call {
                    function: Box::new(IrExpr::Variable(name.to_string())),
                    args,
                };
            }
        }
    }
    IrExpr::Call {
        function: Box::new(lower_expr(&call.function.node)),
        args: call.args.iter().map(|a| lower_expr(&a.node)).collect(),
    }
}

fn lower_pattern(pattern: &ast::Pattern) -> IrPattern {
    match pattern {
        ast::Pattern::Ident(id) => IrPattern::Ident(id.name.clone()),
        ast::Pattern::Literal(lit) => IrPattern::Literal(lower_literal(lit)),
        ast::Pattern::Wildcard => IrPattern::Wildcard,
        ast::Pattern::Tuple(items) => {
            IrPattern::Tuple(items.iter().map(|i| lower_pattern(&i.node)).collect())
        }
        ast::Pattern::Array(items) => {
            IrPattern::Array(items.iter().map(|i| lower_pattern(&i.node)).collect())
        }
        ast::Pattern::Struct(name, fields) => IrPattern::Struct(
            name.name.clone(),
            fields
                .iter()
                .map(|(n, p)| {
                    (
                        n.name.clone(),
                        p.as_ref().map(|p| lower_pattern(&p.node)),
                    )
                })
                .collect(),
        ),
        ast::Pattern::EnumStructVariant { enum_name, variant, fields } => {
            IrPattern::EnumStructVariant {
                enum_name: enum_name.as_ref().map(|i| i.name.clone()),
                variant: variant.name.clone(),
                fields: fields
                    .iter()
                    .map(|(n, p)| {
                        (
                            n.name.clone(),
                            p.as_ref().map(|p| lower_pattern(&p.node)),
                        )
                    })
                    .collect(),
            }
        }
        ast::Pattern::EnumVariant { enum_name, variant, fields } => {
            IrPattern::EnumVariant {
                enum_name: enum_name.as_ref().map(|i| i.name.clone()),
                variant: variant.name.clone(),
                fields: fields.iter().map(|p| lower_pattern(&p.node)).collect(),
            }
        }
        ast::Pattern::Or(items) => {
            IrPattern::Or(items.iter().map(|i| lower_pattern(&i.node)).collect())
        }
    }
}

// ============================================================================
// Textual IR printer
// ============================================================================

pub fn print_program(program: &IrProgram) -> String {
    let mut out = String::new();
    out.push_str("tetra-ir v1\n");
    for import in &program.imports {
        out.push_str(&format!("import {}\n", import.join("::")));
    }
    for s in &program.structs {
        out.push_str(&format!("struct {}", s.name));
        if let Some(p) = &s.phase {
            out.push_str(&format!(" @{}", format_phase(p)));
        }
        out.push_str(" {\n");
        for (name, ty) in &s.fields {
            out.push_str(&format!("  {}: {}\n", name, format_type(ty)));
        }
        out.push_str("}\n");
    }
    for c in &program.constants {
        out.push_str(&format!(
            "const {}{} = {}\n",
            c.name,
            c.ty.as_ref()
                .map(|t| format!(": {}", format_type(t)))
                .unwrap_or_default(),
            format_expr(&c.value)
        ));
    }
    for t in &program.transitions {
        out.push_str(&format!(
            "transition {} @{} -> @{}",
            t.name,
            format_phase(&t.from_phase),
            format_phase(&t.to_phase)
        ));
        out.push_str(&format_params(&t.params));
        out.push_str(&format!(" -> {}\n", format_type(&t.return_type)));
        format_block(&t.body, 1, &mut out);
    }
    for m in &program.methods {
        out.push_str(&format!(
            "impl {} {{ fn {}{} -> {}\n",
            m.type_name,
            m.function.name,
            format_params(&m.function.params),
            format_type(&m.function.return_type)
        ));
        format_block(&m.function.body, 1, &mut out);
        out.push_str("}\n");
    }
    for f in &program.functions {
        out.push_str(&format!("fn {}{} -> {}\n", f.name, format_params(&f.params), format_type(&f.return_type)));
        format_block(&f.body, 1, &mut out);
    }
    out
}

fn format_phase(phase: &PhaseId) -> String {
    match phase {
        PhaseId::Single(n) => format!("Phase({})", n),
        PhaseId::Range(a, b) => format!("Phase({}..{})", a, b),
    }
}

fn format_type(ty: &IrType) -> String {
    match ty {
        IrType::Unit => "()".to_string(),
        IrType::Bool => "bool".to_string(),
        IrType::Int { signed, bits } => format!("{}{}", if *signed { "i" } else { "u" }, bits),
        IrType::Float { bits } => format!("f{}", bits),
        IrType::Char => "char".to_string(),
        IrType::String => "String".to_string(),
        IrType::Named(n) => n.clone(),
        IrType::Generic { name, args } => format!(
            "{}<{}>",
            name,
            args.iter().map(format_type).collect::<Vec<_>>().join(", ")
        ),
        IrType::Reference { inner, mutable } => {
            format!("&{}{}", if *mutable { "mut " } else { "" }, format_type(inner))
        }
        IrType::Array { inner, len } => format!("[{}; {}]", format_type(inner), len),
        IrType::Slice(inner) => format!("[{}]", format_type(inner)),
        IrType::Tuple(items) => format!(
            "({})",
            items.iter().map(format_type).collect::<Vec<_>>().join(", ")
        ),
        IrType::Function { params, ret } => format!(
            "fn({}) -> {}",
            params.iter().map(format_type).collect::<Vec<_>>().join(", "),
            format_type(ret)
        ),
        IrType::Phase { inner, phase } => format!("{}@{}", format_type(inner), format_phase(phase)),
        IrType::Folded(inner) => format!("Folded<{}>", format_type(inner)),
        IrType::Superposition(items) => format!(
            "Superposition<{}>",
            items.iter().map(format_type).collect::<Vec<_>>().join(", ")
        ),
        IrType::PhaseMap { key, value } => {
            format!("PhaseMap<{}, {}>", format_type(key), format_type(value))
        }
        IrType::MultiVector => "MultiVector".to_string(),
    }
}

fn format_params(params: &[IrParam]) -> String {
    format!(
        "({})",
        params
            .iter()
            .map(|p| format!(
                "{}{}: {}",
                if p.mutable { "mut " } else { "" },
                p.name,
                format_type(&p.ty)
            ))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

fn format_block(stmts: &[IrStmt], indent: usize, out: &mut String) {
    let pad = "  ".repeat(indent);
    out.push_str(&format!("{}{{\n", pad));
    for stmt in stmts {
        format_stmt(stmt, indent + 1, out);
    }
    out.push_str(&format!("{}}}\n", pad));
}

fn format_stmt(stmt: &IrStmt, indent: usize, out: &mut String) {
    let pad = "  ".repeat(indent);
    match stmt {
        IrStmt::Let { name, mutable, ty, value } => out.push_str(&format!(
            "{}let {}{}{} = {}\n",
            pad,
            if *mutable { "mut " } else { "" },
            name,
            ty.as_ref()
                .map(|t| format!(": {}", format_type(t)))
                .unwrap_or_default(),
            format_expr(value)
        )),
        IrStmt::Assign { target, value } => {
            out.push_str(&format!("{}{} = {}\n", pad, format_expr(target), format_expr(value)))
        }
        IrStmt::Expr(e) => out.push_str(&format!("{}{}\n", pad, format_expr(e))),
        IrStmt::Return(e) => out.push_str(&format!(
            "{}return{}\n",
            pad,
            e.as_ref()
                .map(|e| format!(" {}", format_expr(e)))
                .unwrap_or_default()
        )),
        IrStmt::Break => out.push_str(&format!("{}break\n", pad)),
        IrStmt::Continue => out.push_str(&format!("{}continue\n", pad)),
        IrStmt::If { condition, then_branch, else_branch } => {
            out.push_str(&format!("{}if {} {{\n", pad, format_expr(condition)));
            for s in then_branch {
                format_stmt(s, indent + 1, out);
            }
            out.push_str(&format!("{}}}", pad));
            if !else_branch.is_empty() {
                out.push_str(" else {\n");
                for s in else_branch {
                    format_stmt(s, indent + 1, out);
                }
                out.push_str(&format!("{}}}", pad));
            }
            out.push('\n');
        }
        IrStmt::While { condition, body } => {
            out.push_str(&format!("{}while {} {{\n", pad, format_expr(condition)));
            for s in body {
                format_stmt(s, indent + 1, out);
            }
            out.push_str(&format!("{}}}\n", pad));
        }
        IrStmt::Loop(body) => {
            out.push_str(&format!("{}loop {{\n", pad));
            for s in body {
                format_stmt(s, indent + 1, out);
            }
            out.push_str(&format!("{}}}\n", pad));
        }
        IrStmt::For { var, iter, body } => {
            out.push_str(&format!("{}for {} in {} {{\n", pad, var, format_expr(iter)));
            for s in body {
                format_stmt(s, indent + 1, out);
            }
            out.push_str(&format!("{}}}\n", pad));
        }
        IrStmt::FoldPhase { source, target_phase } => out.push_str(&format!(
            "{}fold_phase {}, @{}\n",
            pad,
            format_expr(source),
            format_phase(target_phase)
        )),
        IrStmt::UnfoldPhase { folded, target } => out.push_str(&format!(
            "{}unfold_phase {}{}\n",
            pad,
            format_expr(folded),
            target
                .as_ref()
                .map(|t| format!(" -> {}", t))
                .unwrap_or_default()
        )),
        IrStmt::JumpPhase { target_phase, condition } => out.push_str(&format!(
            "{}jump @{}{}\n",
            pad,
            format_phase(target_phase),
            condition
                .as_ref()
                .map(|c| format!(" if {}", format_expr(c)))
                .unwrap_or_default()
        )),
        IrStmt::ContinuePhase { target_phase } => {
            out.push_str(&format!("{}continue @{}\n", pad, format_phase(target_phase)))
        }
        IrStmt::AssertPhase { condition, expected_phase } => out.push_str(&format!(
            "{}assert_phase {}, @{}\n",
            pad,
            format_expr(condition),
            format_phase(expected_phase)
        )),
    }
}

fn format_expr(expr: &IrExpr) -> String {
    match expr {
        IrExpr::Literal(lit) => match lit {
            IrLiteral::Integer(v) => v.to_string(),
            IrLiteral::Float(v) => v.to_string(),
            IrLiteral::String(s) => format!("{:?}", s),
            IrLiteral::Char(c) => format!("{:?}", c),
            IrLiteral::Bool(b) => b.to_string(),
            IrLiteral::Unit => "()".to_string(),
        },
        IrExpr::Variable(name) => name.clone(),
        IrExpr::Path(path) => path.join("::"),
        IrExpr::Unary { op, expr } => format!(
            "{}{}",
            match op {
                IrUnOp::Not => "!",
                IrUnOp::Neg => "-",
            },
            format_expr(expr)
        ),
        IrExpr::Binary { op, left, right } => format!(
            "({} {} {})",
            format_expr(left),
            match op {
                IrBinOp::Add => "+",
                IrBinOp::Sub => "-",
                IrBinOp::Mul => "*",
                IrBinOp::Div => "/",
                IrBinOp::Rem => "%",
                IrBinOp::Eq => "==",
                IrBinOp::Ne => "!=",
                IrBinOp::Lt => "<",
                IrBinOp::Le => "<=",
                IrBinOp::Gt => ">",
                IrBinOp::Ge => ">=",
                IrBinOp::And => "&&",
                IrBinOp::Or => "||",
                IrBinOp::Assign => "=",
            },
            format_expr(right)
        ),
        IrExpr::Call { function, args } => format!(
            "{}({})",
            format_expr(function),
            args.iter().map(format_expr).collect::<Vec<_>>().join(", ")
        ),
        IrExpr::MethodCall { receiver, method, args } => format!(
            "{}.{}({})",
            format_expr(receiver),
            method,
            args.iter().map(format_expr).collect::<Vec<_>>().join(", ")
        ),
        IrExpr::FieldAccess { object, field } => format!("{}.{}", format_expr(object), field),
        IrExpr::TupleFieldAccess { object, index } => format!("{}.{}", format_expr(object), index),
        IrExpr::Index { object, index } => {
            format!("{}[{}]", format_expr(object), format_expr(index))
        }
        IrExpr::If { condition, then_expr, else_expr } => format!(
            "(if {} then {} else {})",
            format_expr(condition),
            format_expr(then_expr),
            format_expr(else_expr)
        ),
        IrExpr::Match { expr, arms } => format!(
            "match {} {{ {} }}",
            format_expr(expr),
            arms.iter()
                .map(|a| format!("{} => {}", format_pattern(&a.pattern), format_expr(&a.body)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        IrExpr::Tuple(items) => format!(
            "({})",
            items.iter().map(format_expr).collect::<Vec<_>>().join(", ")
        ),
        IrExpr::Array(items) => format!(
            "[{}]",
            items.iter().map(format_expr).collect::<Vec<_>>().join(", ")
        ),
        IrExpr::Block(stmts) => {
            let mut out = String::from("{ ");
            for s in stmts {
                out.push_str(&format!("{:?}; ", s));
            }
            out.push('}');
            out
        }
        IrExpr::Closure { params, body, .. } => {
            format!("|{}| {}", params.join(", "), format_expr(body))
        }
        IrExpr::StructLiteral { name, fields } => format!(
            "{} {{ {} }}",
            name,
            fields
                .iter()
                .map(|(n, e)| format!("{}: {}", n, format_expr(e)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        IrExpr::EnumStructLiteral { enum_name, variant, fields } => format!(
            "{}::{} {{ {} }}",
            enum_name,
            variant,
            fields
                .iter()
                .map(|(n, e)| format!("{}: {}", n, format_expr(e)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        IrExpr::Superpose { branches } => format!(
            "superpose {{ {} }}",
            branches
                .iter()
                .map(|(phase, e)| match phase {
                    Some(p) => format!("@{}: {}", format_phase(p), format_expr(e)),
                    None => format_expr(e),
                })
                .collect::<Vec<_>>()
                .join(", ")
        ),
        IrExpr::Fold { value, target_phase, key } => format!(
            "fold({}{}{})",
            format_expr(value),
            target_phase
                .as_ref()
                .map(|p| format!(", @{}", format_phase(p)))
                .unwrap_or_default(),
            key.as_ref()
                .map(|k| format!(", key={}", format_expr(k)))
                .unwrap_or_default()
        ),
        IrExpr::Unfold { folded, key } => format!(
            "unfold({}{})",
            format_expr(folded),
            key.as_ref()
                .map(|k| format!(", key={}", format_expr(k)))
                .unwrap_or_default()
        ),
        IrExpr::Transition { value, target_phase } => {
            format!("{} -> @{}", format_expr(value), format_phase(target_phase))
        }
        IrExpr::PhaseTransition { target_phase, target } => match target_phase {
            Some(p) => format!("phase_transition(@{})", format_phase(p)),
            None => format!("phase_transition({})", format_expr(target)),
        },
        IrExpr::CurrentPhase => "current_phase()".to_string(),
        IrExpr::MemoryRead { space, address } => {
            format!("mem_read[{:?}]({})", space, format_expr(address))
        }
        IrExpr::MemoryWrite { space, address, value } => format!(
            "mem_write[{:?}]({}, {})",
            space,
            format_expr(address),
            format_expr(value)
        ),
    }
}

fn format_pattern(pattern: &IrPattern) -> String {
    match pattern {
        IrPattern::Ident(name) => name.clone(),
        IrPattern::Literal(lit) => format_expr(&IrExpr::Literal(lit.clone())),
        IrPattern::Wildcard => "_".to_string(),
        IrPattern::Tuple(items) => format!(
            "({})",
            items.iter().map(format_pattern).collect::<Vec<_>>().join(", ")
        ),
        IrPattern::Array(items) => format!(
            "[{}]",
            items.iter().map(format_pattern).collect::<Vec<_>>().join(", ")
        ),
        IrPattern::Struct(name, fields) => format!(
            "{} {{ {} }}",
            name,
            fields
                .iter()
                .map(|(n, p)| match p {
                    Some(p) => format!("{}: {}", n, format_pattern(p)),
                    None => n.clone(),
                })
                .collect::<Vec<_>>()
                .join(", ")
        ),
        IrPattern::EnumStructVariant { enum_name, variant, fields } => {
            let mut out = String::new();
            if let Some(e) = enum_name {
                out.push_str(e);
                out.push_str("::");
            }
            out.push_str(variant);
            out.push_str(" { ");
            out.push_str(
                &fields
                    .iter()
                    .map(|(n, p)| match p {
                        Some(p) => format!("{}: {}", n, format_pattern(p)),
                        None => n.clone(),
                    })
                    .collect::<Vec<_>>()
                    .join(", "),
            );
            out.push_str(" }");
            out
        }
        IrPattern::EnumVariant { enum_name, variant, fields } => {
            let mut out = String::new();
            if let Some(e) = enum_name {
                out.push_str(e);
                out.push_str("::");
            }
            out.push_str(variant);
            if !fields.is_empty() {
                out.push('(');
                out.push_str(
                    &fields
                        .iter()
                        .map(format_pattern)
                        .collect::<Vec<_>>()
                        .join(", "),
                );
                out.push(')');
            }
            out
        }
        IrPattern::Or(items) => items
            .iter()
            .map(format_pattern)
            .collect::<Vec<_>>()
            .join(" | "),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compiler::parser::Parser;

    fn lower(source: &str) -> IrProgram {
        let mut parser = Parser::new(source);
        let program = parser.parse_program().expect("parse failed");
        lower_program(&program)
    }

    #[test]
    fn lowers_hello_world_function() {
        let ir = lower(r#"fn main_fn() -> String { return "Hello, world!"; }"#);
        assert_eq!(ir.functions.len(), 1);
        let f = &ir.functions[0];
        assert_eq!(f.name, "main_fn");
        assert_eq!(f.return_type, IrType::String);
        assert_eq!(
            f.body,
            vec![IrStmt::Return(Some(IrExpr::Literal(IrLiteral::String(
                "Hello, world!".to_string()
            ))))]
        );
    }

    #[test]
    fn lowers_arithmetic_variables_and_control_flow() {
        let ir = lower(
            r#"
            fn main_fn() -> u64 {
                let mut acc: u64 = 0;
                let mut i = 0;
                while (i < 10) {
                    if (i % 2 == 0) { acc = acc + i; } else { acc = acc - 1; }
                    i = i + 1;
                }
                return acc;
            }
            "#,
        );
        let f = &ir.functions[0];
        assert_eq!(f.return_type, IrType::Int { signed: false, bits: 64 });
        assert!(matches!(&f.body[0], IrStmt::Let { name, ty: Some(IrType::Int { .. }), .. } if name == "acc"));
        assert!(matches!(&f.body[2], IrStmt::While { .. }));
        let while_body = match &f.body[2] {
            IrStmt::While { body, .. } => body,
            _ => unreachable!(),
        };
        assert!(matches!(&while_body[0], IrStmt::If { .. }));
    }

    #[test]
    fn lowers_phase_declarations_and_operations() {
        let ir = lower(
            r#"
            struct@Phase(0) Message { id: u32 };
            transition encrypt@Phase(0)->@Phase(1)(msg: Message) -> Vec<u8> {
                jump@Phase(1);
            }
            fn main_fn() -> u64 {
                jump@Phase(7);
                let folded = fold_scalar(84.0, 7);
                let v = unfold_scalar(folded, 7);
                let p = phase_transition(1);
                phase_write(5, 42);
                let r = phase_read(5);
                let s = superpose { Phase(7): v, Phase(3): v };
                let f = fold(v, Phase(7));
                let u = unfold(f);
                return r + s + p;
            }
            "#,
        );
        assert_eq!(ir.structs.len(), 1);
        assert_eq!(ir.structs[0].phase, Some(PhaseId::Single(0)));
        assert_eq!(ir.transitions.len(), 1);
        assert_eq!(ir.transitions[0].from_phase, PhaseId::Single(0));
        assert_eq!(ir.transitions[0].to_phase, PhaseId::Single(1));
        let f = &ir.functions[0];
        assert!(matches!(f.body[0], IrStmt::JumpPhase { target_phase: PhaseId::Single(7), .. }));
        assert!(matches!(&f.body[1], IrStmt::Let { value: IrExpr::Fold { target_phase: None, key: Some(_), .. }, .. }));
        assert!(matches!(&f.body[2], IrStmt::Let { value: IrExpr::Unfold { key: Some(_), .. }, .. }));
        assert!(matches!(&f.body[3], IrStmt::Let { value: IrExpr::PhaseTransition { target_phase: Some(PhaseId::Single(1)), .. }, .. }));
        assert!(matches!(&f.body[4], IrStmt::Expr(IrExpr::MemoryWrite { space: MemorySpace::PhaseLocal, .. })));
        assert!(matches!(&f.body[5], IrStmt::Let { value: IrExpr::MemoryRead { space: MemorySpace::PhaseLocal, .. }, .. }));
        assert!(matches!(&f.body[6], IrStmt::Let { value: IrExpr::Superpose { .. }, .. }));
        assert!(matches!(&f.body[7], IrStmt::Let { value: IrExpr::Fold { target_phase: Some(PhaseId::Single(7)), .. }, .. }));
        assert!(matches!(&f.body[8], IrStmt::Let { value: IrExpr::Unfold { key: None, .. }, .. }));
    }

    #[test]
    fn textual_printer_includes_functions_and_phase_ops() {
        let ir = lower("fn main_fn() -> u64 { jump@Phase(2); return 1; }");
        let text = print_program(&ir);
        assert!(text.contains("tetra-ir v1"));
        assert!(text.contains("fn main_fn() -> u64"));
        assert!(text.contains("jump @Phase(2)"));
    }
}
