//! Core type checking logic for the Tetra compiler.
//!
//! Walks the AST and performs:
//! - Type inference and checking for all expressions and statements
//! - Phase annotation validation
//! - Phase compatibility checking between 4D constructs
//! - Error accumulation and reporting

use std::collections::HashMap;
use crate::compiler::parser::ast::*;
use crate::compiler::lexer::token::Span;
use super::types::*;
use super::error::*;

/// The main type checker for Tetra programs.
pub struct TypeChecker {
    /// The type environment tracking all in-scope bindings.
    pub env: TypeEnv,
    /// The current phase context (if any). None means no specific phase context.
    pub current_phase: Option<PhaseId>,
    /// Accumulated type errors.
    pub errors: Vec<TypeError>,
    /// Source span associated with each accumulated type error (parallel to
    /// `errors`; `None` when no statement/item span was active).
    pub error_spans: Vec<Option<Span>>,
    /// Span of the statement/item currently being checked.
    current_span: Option<Span>,
    /// Whether to continue checking after errors.
    pub continue_on_error: bool,
    /// Struct name -> field types, for field-access type checking.
    pub struct_fields: HashMap<String, Vec<(String, Type)>>,
    /// Enum name -> variant definitions.
    pub enum_variants: HashMap<String, Vec<(String, EnumVariantShape)>>,
    /// Type name -> method name -> (params, return type)
    pub impl_methods: HashMap<String, HashMap<String, (Vec<Type>, Option<Type>)>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum EnumVariantShape {
    Unit,
    Tuple(Vec<Type>),
    Struct(Vec<(String, Type)>),
}

impl TypeChecker {
    /// Create a new TypeChecker with an empty environment.
    pub fn new() -> Self {
        Self {
            env: TypeEnv::new(),
            current_phase: None,
            errors: Vec::new(),
            error_spans: Vec::new(),
            current_span: None,
            continue_on_error: true,
            struct_fields: HashMap::new(),
            enum_variants: HashMap::new(),
            impl_methods: HashMap::new(),
        }
    }

    /// Report a type error.
    fn report(&mut self, error: TypeError) {
        self.error_spans.push(self.current_span.clone());
        self.errors.push(error);
    }

    /// Report a type error and return the error type for cascading.
    fn report_and_return_error(&mut self, error: TypeError) -> Type {
        self.error_spans.push(self.current_span.clone());
        self.errors.push(error);
        Type::Error
    }

    // ========================================================================
    // Program-Level Checking
    // ========================================================================

    /// Type-check an entire program.
    pub fn check_program(&mut self, program: &Program) -> TypeResult<()> {
        // First pass: collect all top-level declarations into the environment
        self.collect_declarations(program);

        // Second pass: type-check each item
        for item in &program.items {
            self.current_span = Some(item.span.clone());
            self.check_item(&item.node);
        }

        if self.errors.is_empty() {
            Ok(())
        } else {
            // Return the first error
            Err(self.errors[0].clone())
        }
    }

    /// Collect all type and function declarations into the environment
    /// before type-checking bodies.
    fn collect_declarations(&mut self, program: &Program) {
        for item in &program.items {
            self.collect_item(&item.node);
        }
    }

    fn collect_item(&mut self, item: &Item) {
        match item {
            Item::Fn(fn_decl) => {
                for gp in &fn_decl.generic_params {
                    let constraints: Vec<TypeBound> = gp
                        .node
                        .constraints
                        .iter()
                        .map(|c| TypeBound::new(c.node.trait_name.name.clone()))
                        .collect();
                    let ty = Type::GenericParam(gp.node.name.name.clone(), constraints);
                    self.env.insert_generic(gp.node.name.name.clone(), ty);
                }
                let param_types: Vec<Type> = fn_decl
                    .params
                    .iter()
                    .map(|p| self.ast_type_to_type(&p.node.typ.node))
                    .collect();
                let return_type = fn_decl
                    .return_type
                    .as_ref()
                    .map(|rt| self.ast_type_to_type(&rt.node));
                self.env.insert_function(
                    fn_decl.name.name.clone(),
                    param_types,
                    return_type,
                    None, // phase will be inferred from body
                );
                for gp in &fn_decl.generic_params {
                    self.env.remove_generic(&gp.node.name.name);
                }
            }
            Item::Struct(struct_decl) => {
                let ty = Type::Named(struct_decl.name.name.clone());
                self.env.insert_type(struct_decl.name.name.clone(), ty);
                let fields: Vec<(String, Type)> = struct_decl
                    .fields
                    .iter()
                    .map(|f| {
                        (
                            f.node.name.name.clone(),
                            self.ast_type_to_type(&f.node.typ.node),
                        )
                    })
                    .collect();
                self.struct_fields.insert(struct_decl.name.name.clone(), fields);
            }
            Item::Impl(impl_decl) => {
                let type_name = impl_decl.type_name.name.clone();
                for entry in &impl_decl.items {
                    if let ImplItem::Fn(fn_decl) = &entry.node {
                        let param_types: Vec<Type> = fn_decl
                            .params
                            .iter()
                            .map(|p| self.ast_type_to_type(&p.node.typ.node))
                            .collect();
                        let return_type = fn_decl
                            .return_type
                            .as_ref()
                            .map(|rt| self.ast_type_to_type(&rt.node));
                        self.impl_methods
                            .entry(type_name.clone())
                            .or_default()
                            .insert(fn_decl.name.name.clone(), (param_types, return_type));
                    }
                }
            }
            Item::Enum(enum_decl) => {
                let ty = Type::Named(enum_decl.name.name.clone());
                self.env.insert_type(enum_decl.name.name.clone(), ty);
                let variants = enum_decl
                    .variants
                    .iter()
                    .map(|v| match &v.node {
                        EnumVariant::Simple(id) => (id.name.clone(), EnumVariantShape::Unit),
                        EnumVariant::Tuple(id, tys) => (
                            id.name.clone(),
                            EnumVariantShape::Tuple(
                                tys.iter().map(|t| self.ast_type_to_type(&t.node)).collect(),
                            ),
                        ),
                        EnumVariant::Struct(id, fields) => (
                            id.name.clone(),
                            EnumVariantShape::Struct(
                                fields
                                    .iter()
                                    .map(|f| {
                                        (
                                            f.node.name.name.clone(),
                                            self.ast_type_to_type(&f.node.typ.node),
                                        )
                                    })
                                    .collect(),
                            ),
                        ),
                    })
                    .collect();
                self.enum_variants.insert(enum_decl.name.name.clone(), variants);
            }
            Item::Const(_const_decl) => {
                // Will be type-checked in the second pass
            }
            Item::Transition(transition_decl) => {
                let param_types: Vec<Type> = transition_decl
                    .params
                    .iter()
                    .map(|p| self.ast_type_to_type(&p.node.typ.node))
                    .collect();
                let return_type = transition_decl
                    .return_type
                    .as_ref()
                    .map(|rt| self.ast_type_to_type(&rt.node));
                self.env.insert_function(
                    transition_decl.name.name.clone(),
                    param_types,
                    return_type,
                    Some(transition_decl.from_phase.clone()),
                );
            }
            _ => {}
        }
    }

    // ========================================================================
    // Item Checking
    // ========================================================================

    fn check_item(&mut self, item: &Item) {
        match item {
            Item::Fn(fn_decl) => self.check_fn_decl(fn_decl),
            Item::Struct(struct_decl) => self.check_struct_decl(struct_decl),
            Item::Enum(enum_decl) => self.check_enum_decl(enum_decl),
            Item::Const(const_decl) => self.check_const_decl(const_decl),
            Item::Transition(transition_decl) => self.check_transition_decl(transition_decl),
            Item::Impl(impl_decl) => self.check_impl_decl(impl_decl),
            Item::Module(module_decl) => {
                for item in &module_decl.items {
                    self.check_item(&item.node);
                }
            }
            Item::Import(_) | Item::Use(_) => {
                // Import/use declarations are validated during name resolution
                // For the simple type checker, these are no-ops
            }
        }
    }

    /// Type-check a function declaration.
    fn check_fn_decl(&mut self, fn_decl: &FnDecl) {
        // Enter a new scope for the function body
        self.env.enter_scope();

        // Register generic parameters in the environment
        for gp in &fn_decl.generic_params {
            let constraints: Vec<TypeBound> = gp
                .node
                .constraints
                .iter()
                .map(|c| TypeBound::new(c.node.trait_name.name.clone()))
                .collect();
            let ty = Type::GenericParam(gp.node.name.name.clone(), constraints);
            self.env.insert_generic(gp.node.name.name.clone(), ty);
        }

        // Register function parameters in the environment
        for param in &fn_decl.params {
            let ty = self.ast_type_to_type(&param.node.typ.node);
            self.env.insert_variable(param.node.name.name.clone(), ty, None);
        }

        // Check the function body
        let body_type = self.check_block(&fn_decl.body.node);

        // Check return type matches declared return type
        if let Some(declared_ret) = &fn_decl.return_type {
            let declared_ret_type = self.ast_type_to_type(&declared_ret.node);
            if !types_compatible(&body_type, &declared_ret_type) {
                self.report(TypeError::type_mismatch(
                    declared_ret_type.name(),
                    body_type.name(),
                    &format!("return type of function `{}`", fn_decl.name.name),
                ));
            }
        }

        // Clean up generic parameters
        for gp in &fn_decl.generic_params {
            self.env.remove_generic(&gp.node.name.name);
        }

        self.env.exit_scope();
    }

    /// Validate a struct declaration.
    fn check_struct_decl(&mut self, struct_decl: &StructDecl) {
        // Validate phase annotation if present
        if let Some(phase) = &struct_decl.phase {
            if let Err(reason) = phase.validate() {
                self.report(TypeError::InvalidPhaseAnnotation {
                    phase: phase.clone(),
                    reason,
                });
            }
        }

        // Register generic parameters for field type checking
        for gp in &struct_decl.generic_params {
            let constraints: Vec<TypeBound> = gp
                .node
                .constraints
                .iter()
                .map(|c| TypeBound::new(c.node.trait_name.name.clone()))
                .collect();
            let ty = Type::GenericParam(gp.node.name.name.clone(), constraints);
            self.env.insert_generic(gp.node.name.name.clone(), ty);
        }

        // Validate field types exist
        for field in &struct_decl.fields {
            let field_type = self.ast_type_to_type(&field.node.typ.node);
            // If the type is Unknown and not a generic, it might be undefined
            if field_type == Type::Unknown {
                if let TypeExpr::Named(ident) = &field.node.typ.node {
                    if !self.env.is_generic(&ident.name) {
                        self.report(TypeError::UndefinedType {
                            name: ident.name.clone(),
                        });
                    }
                }
            }
        }

        // Clean up
        for gp in &struct_decl.generic_params {
            self.env.remove_generic(&gp.node.name.name);
        }
    }

    /// Validate an enum declaration.
    fn check_enum_decl(&mut self, enum_decl: &EnumDecl) {
        for gp in &enum_decl.generic_params {
            let constraints: Vec<TypeBound> = gp
                .node
                .constraints
                .iter()
                .map(|c| TypeBound::new(c.node.trait_name.name.clone()))
                .collect();
            let ty = Type::GenericParam(gp.node.name.name.clone(), constraints);
            self.env.insert_generic(gp.node.name.name.clone(), ty);
        }

        for variant in &enum_decl.variants {
            match &variant.node {
                EnumVariant::Simple(_) => {}
                EnumVariant::Tuple(_, types) => {
                    for ty in types {
                        let _ = self.ast_type_to_type(&ty.node);
                    }
                }
                EnumVariant::Struct(_, fields) => {
                    for field in fields {
                        let _ = self.ast_type_to_type(&field.node.typ.node);
                    }
                }
            }
        }

        for gp in &enum_decl.generic_params {
            self.env.remove_generic(&gp.node.name.name);
        }
    }

    /// Check a constant declaration.
    fn check_const_decl(&mut self, const_decl: &ConstDecl) {
        let value_type = self.check_expr(&const_decl.value.node);
        if let Some(annotated_type) = &const_decl.typ {
            let declared_type = self.ast_type_to_type(&annotated_type.node);
            if !types_compatible(&value_type, &declared_type) {
                self.report(TypeError::AssignmentMismatch {
                    name: const_decl.name.name.clone(),
                    expected: declared_type.name(),
                    actual: value_type.name(),
                });
            }
        }
        self.env.insert_variable(const_decl.name.name.clone(), value_type, None);
    }

    /// Check a transition declaration.
    fn check_transition_decl(&mut self, transition_decl: &TransitionDecl) {
        // Validate the phase IDs
        if let Err(reason) = transition_decl.from_phase.validate() {
            self.report(TypeError::InvalidPhaseAnnotation {
                phase: transition_decl.from_phase.clone(),
                reason,
            });
        }
        if let Err(reason) = transition_decl.to_phase.validate() {
            self.report(TypeError::InvalidPhaseAnnotation {
                phase: transition_decl.to_phase.clone(),
                reason,
            });
        }

        // Set the current phase context to the source phase
        let saved_phase = self.current_phase.clone();
        self.current_phase = Some(transition_decl.from_phase.clone());

        self.env.enter_scope();

        // Register parameters
        for param in &transition_decl.params {
            let ty = self.ast_type_to_type(&param.node.typ.node);
            self.env.insert_variable(
                param.node.name.name.clone(),
                ty,
                Some(transition_decl.from_phase.clone()),
            );
        }

        // Check the body
        let _body_type = self.check_block(&transition_decl.body.node);

        self.env.exit_scope();
        self.current_phase = saved_phase;
    }

    /// Check an impl declaration.
    fn check_impl_decl(&mut self, impl_decl: &ImplDecl) {
        self.env.enter_scope();

        for item in &impl_decl.items {
            match &item.node {
                ImplItem::Fn(fn_decl) => self.check_fn_decl(fn_decl),
                ImplItem::Const(const_decl) => self.check_const_decl(const_decl),
            }
        }

        self.env.exit_scope();
    }

    // ========================================================================
    // Statement Checking
    // ========================================================================

    /// Type-check a block, returning the type of the last expression (if any).
    fn check_block(&mut self, block: &Block) -> Type {
        self.env.enter_scope();

        let mut last_type = Type::Unit;

        for stmt in &block.stmts {
            self.current_span = Some(stmt.span.clone());
            last_type = self.check_stmt(&stmt.node);
        }

        self.env.exit_scope();
        last_type
    }

    /// Type-check a single statement, returning its type.
    fn check_stmt(&mut self, stmt: &Stmt) -> Type {
        match stmt {
            Stmt::Expr(expr) => self.check_expr(&expr.node),
            Stmt::Let(let_stmt) => self.check_let_stmt(let_stmt),
            Stmt::Return(expr) => self.check_return_stmt(expr),
            Stmt::If(if_stmt) => self.check_if_stmt(if_stmt),
            Stmt::Loop(block) => {
                let _ = self.check_block(&block.node);
                Type::Unit
            }
            Stmt::While(cond, body) => {
                let cond_type = self.check_expr(&cond.node);
                self.expect_type(&cond_type, &Type::Bool, "while condition");
                let _ = self.check_block(&body.node);
                Type::Unit
            }
            Stmt::For(var, iter, body) => {
                let iter_type = self.check_expr(&iter.node);
                // Infer the element type from the iterator
                let elem_type = self.iter_element_type(&iter_type);
                self.env.insert_variable(var.name.clone(), elem_type, None);
                let _ = self.check_block(&body.node);
                Type::Unit
            }
            Stmt::Break | Stmt::Continue => Type::Unit,

            // 4D-specific statements
            Stmt::FoldPhase(fold) => self.check_fold_phase_stmt(fold),
            Stmt::UnfoldPhase(unfold) => self.check_unfold_phase_stmt(unfold),
            Stmt::JumpPhase(jump) => self.check_jump_phase_stmt(jump),
            Stmt::ContinuePhase(cont) => self.check_continue_phase_stmt(cont),
            Stmt::AssertPhase(assert) => self.check_assert_phase_stmt(assert),
        }
    }

    fn check_let_stmt(&mut self, let_stmt: &LetStmt) -> Type {
        let value_type = self.check_expr(&let_stmt.value.node);

        // If there's a type annotation, check it matches
        if let Some(annotated) = &let_stmt.typ {
            let declared_type = self.ast_type_to_type(&annotated.node);
            if !types_compatible(&value_type, &declared_type) {
                self.report(TypeError::AssignmentMismatch {
                    name: let_stmt.name.name.clone(),
                    expected: declared_type.name(),
                    actual: value_type.name(),
                });
            }
        }

        self.env.insert_variable(
            let_stmt.name.name.clone(),
            value_type.clone(),
            self.current_phase.clone(),
        );

        Type::Unit
    }

    fn check_return_stmt(&mut self, expr: &Option<Node<Expr>>) -> Type {
        match expr {
            Some(e) => self.check_expr(&e.node),
            None => Type::Unit,
        }
    }

    fn check_if_stmt(&mut self, if_stmt: &IfStmt) -> Type {
        let cond_type = self.check_expr(&if_stmt.condition.node);
        self.expect_type(&cond_type, &Type::Bool, "if condition");

        let then_type = self.check_block(&if_stmt.then_block);

        // Check elif branches
        for (elif_cond, elif_body) in &if_stmt.elifs {
            let elif_cond_type = self.check_expr(&elif_cond.node);
            self.expect_type(&elif_cond_type, &Type::Bool, "elif condition");
            let elif_block_type = self.check_block(elif_body);
            if !types_compatible(&then_type, &elif_block_type) {
                self.report(TypeError::type_mismatch(
                    then_type.name(),
                    elif_block_type.name(),
                    "if/elif branches",
                ));
            }
        }

        // Check else branch
        if let Some(else_block) = &if_stmt.else_block {
            let else_type = self.check_block(else_block);
            if !types_compatible(&then_type, &else_type) {
                self.report(TypeError::type_mismatch(
                    then_type.name(),
                    else_type.name(),
                    "if/else branches",
                ));
            }
            then_type
        } else {
            Type::Unit
        }
    }

    // ========================================================================
    // Expression Checking
    // ========================================================================

    /// Type-check an expression, returning its type.
    fn check_expr(&mut self, expr: &Expr) -> Type {
        match expr {
            // Literals
            Expr::Literal(lit) => self.literal_type(lit),

            // Names
            Expr::Ident(ident) => self.check_ident_expr(ident),
            Expr::Path(path) => self.check_path_expr(path),

            // Operators
            Expr::Unary(op, operand) => self.check_unary_expr(op, operand),
            Expr::Binary(op, left, right) => self.check_binary_expr(op, left, right),

            // Control flow
            Expr::IfExpr(if_expr) => self.check_if_expr(if_expr),
            Expr::Match(match_expr) => self.check_match_expr(match_expr),

            // Constructs
            Expr::Tuple(elements) => self.check_tuple_expr(elements),
            Expr::Array(elements) => self.check_array_expr(elements),
            Expr::Block(block) => self.check_block(&block.node),
            Expr::Closure(closure) => self.check_closure_expr(closure),
            Expr::StructLiteral(struct_lit) => self.check_struct_literal_expr(struct_lit),
            Expr::EnumStructLiteral(enum_lit) => self.check_enum_struct_literal_expr(enum_lit),

            // Access
            Expr::FieldAccess(obj, field) => self.check_field_access(obj, field),
            Expr::TupleFieldAccess(obj, idx) => self.check_tuple_field_access(obj, *idx),
            Expr::Index(obj, index) => self.check_index_expr(obj, index),

            // Calls
            Expr::Call(call) => self.check_call_expr(call),
            Expr::MethodCall(obj, method, args) => self.check_method_call(obj, method, args),

            // 4D-Specific expressions
            Expr::Superpose(superpose) => self.check_superpose_expr(superpose),
            Expr::SuperposeLabeled(labeled) => self.check_superpose_labeled_expr(labeled),
            Expr::Fold(fold) => self.check_fold_expr(fold),
            Expr::Unfold(unfold) => self.check_unfold_expr(unfold),
            Expr::TransitionExpr(transition) => self.check_transition_expr(transition),
            Expr::CurrentPhase => self.check_current_phase_expr(),
        }
    }

    /// Determine the type of a literal.
    fn literal_type(&self, lit: &Literal) -> Type {
        match lit {
            Literal::Integer(_) => Type::I64,  // Default integer type
            Literal::Float(_) => Type::F64,    // Default float type
            Literal::String(_) => Type::String,
            Literal::Char(_) => Type::Char,
            Literal::Boolean(_) => Type::Bool,
            Literal::Unit => Type::Unit,
        }
    }

    /// Check an identifier expression.
    fn check_ident_expr(&mut self, ident: &Ident) -> Type {
        match self.env.lookup_variable(&ident.name) {
            Some((ty, phase)) => {
                // Check phase compatibility if we're in a phase context
                if let Some(current) = &self.current_phase {
                    if let Some(var_phase) = &phase {
                        if !phases_overlap(current, var_phase) {
                            self.report(TypeError::phase_incompatibility(
                                format!("{:?}", current),
                                format!("{:?}", var_phase),
                                &format!("accessing variable `{}`", ident.name),
                            ));
                        }
                    }
                }
                ty
            }
            None => {
                // Check if it's a generic parameter
                if let Some(ty) = self.env.lookup_generic(&ident.name) {
                    return ty;
                }
                // Check if it's a type name (used in constructors)
                if let Some(_ty) = self.env.lookup_type(&ident.name) {
                    return Type::Named(ident.name.clone());
                }
                self.report_and_return_error(TypeError::undefined_variable(&ident.name))
            }
        }
    }

    /// Check a unary expression.
    fn check_unary_expr(&mut self, op: &UnOp, operand: &Node<Expr>) -> Type {
        let operand_type = self.check_expr(&operand.node);

        match op {
            UnOp::Neg => {
                if !operand_type.is_numeric()
                    && !matches!(operand_type, Type::GenericParam(..) | Type::Unknown)
                {
                    self.report(TypeError::IncompatibleUnaryOp {
                        op: "-".to_string(),
                        operand: operand_type.name(),
                    });
                }
                operand_type
            }
            UnOp::Not => {
                self.expect_type(&operand_type, &Type::Bool, "! operator");
                Type::Bool
            }
        }
    }

    /// Check a binary expression.
    fn check_binary_expr(&mut self, op: &BinOp, left: &Node<Expr>, right: &Node<Expr>) -> Type {
        let left_type = self.check_expr(&left.node);
        let right_type = self.check_expr(&right.node);

        match op {
            // Arithmetic operators
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => {
                let generic = matches!(left_type, Type::GenericParam(..) | Type::Unknown)
                    || matches!(right_type, Type::GenericParam(..) | Type::Unknown);
                if !generic && (!left_type.is_numeric() || !right_type.is_numeric()) {
                    self.report(TypeError::IncompatibleBinaryOp {
                        op: format!("{:?}", op),
                        left: left_type.name(),
                        right: right_type.name(),
                    });
                }
                // For now, just return the left type (coercion handled later)
                left_type
            }

            // Comparison operators
            BinOp::Eq | BinOp::Ne => {
                if !types_compatible(&left_type, &right_type) {
                    self.report(TypeError::IncompatibleBinaryOp {
                        op: format!("{:?}", op),
                        left: left_type.name(),
                        right: right_type.name(),
                    });
                }
                Type::Bool
            }
            BinOp::Assign => {
                // Assignment returns the type of the assigned value
                right_type.clone()
            }
            BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                let generic = matches!(left_type, Type::GenericParam(..) | Type::Unknown)
                    || matches!(right_type, Type::GenericParam(..) | Type::Unknown);
                if !generic && (!left_type.is_numeric() || !right_type.is_numeric()) {
                    self.report(TypeError::IncompatibleBinaryOp {
                        op: format!("{:?}", op),
                        left: left_type.name(),
                        right: right_type.name(),
                    });
                }
                Type::Bool
            }

            // Logical operators
            BinOp::And | BinOp::Or => {
                self.expect_type(&left_type, &Type::Bool, &format!("{:?} operator", op));
                self.expect_type(&right_type, &Type::Bool, &format!("{:?} operator", op));
                Type::Bool
            }
        }
    }

    /// Check an if expression (ternary).
    fn check_if_expr(&mut self, if_expr: &IfExpr) -> Type {
        let cond_type = self.check_expr(&if_expr.condition.node);
        self.expect_type(&cond_type, &Type::Bool, "if expression condition");

        let then_type = self.check_expr(&if_expr.then_expr.node);
        let else_type = self.check_expr(&if_expr.else_expr.node);

        if !types_compatible(&then_type, &else_type) {
            self.report(TypeError::type_mismatch(
                then_type.name(),
                else_type.name(),
                "if expression branches",
            ));
        }

        then_type
    }

    /// Check a match expression.
    fn check_match_expr(&mut self, match_expr: &MatchExpr) -> Type {
        let scrutinee_type = self.check_expr(&match_expr.expr.node);

        if match_expr.arms.is_empty() {
            return Type::Unit;
        }

        let first_arm_type = self.check_match_arm(&match_expr.arms[0], &scrutinee_type);

        for arm in &match_expr.arms[1..] {
            let arm_type = self.check_match_arm(arm, &scrutinee_type);
            if !types_compatible(&first_arm_type, &arm_type) {
                self.report(TypeError::type_mismatch(
                    first_arm_type.name(),
                    arm_type.name(),
                    "match arms",
                ));
            }
        }

        first_arm_type
    }

    fn check_match_arm(&mut self, arm: &MatchArm, scrutinee_type: &Type) -> Type {
        self.env.enter_scope();

        // Bind pattern variables and validate pattern shape/types.
        self.bind_pattern(&arm.pattern, scrutinee_type);

        // Check guard if present
        if let Some(guard) = &arm.guard {
            let guard_type = self.check_expr(&guard.node);
            self.expect_type(&guard_type, &Type::Bool, "match guard");
        }

        let body_type = self.check_expr(&arm.body.node);

        self.env.exit_scope();
        body_type
    }

    /// Resolve the enum name for an enum pattern and report mismatches.
    fn resolve_pattern_enum(
        &mut self,
        enum_name: &Option<Ident>,
        variant: &Ident,
        ty: &Type,
        span: &Span,
    ) -> Option<String> {
        let prev_span = self.current_span.clone();
        self.current_span = Some(span.clone());
        let actual_enum = match ty {
            Type::Named(n) => Some(n.clone()),
            _ => None,
        };
        let resolved = match (enum_name, actual_enum) {
            (Some(e), Some(actual)) => {
                if e.name != actual {
                    self.report(TypeError::Other {
                        message: format!(
                            "enum pattern `{}::{}` does not match type `{}`",
                            e.name, variant.name, actual
                        ),
                    });
                    self.current_span = prev_span;
                    return None;
                }
                Some(e.name.clone())
            }
            (Some(e), None) => {
                if !matches!(ty, Type::Unknown | Type::Error | Type::GenericParam(..)) {
                    self.report(TypeError::Other {
                        message: format!(
                            "enum pattern `{}::{}` does not match type `{}`",
                            e.name,
                            variant.name,
                            ty.name()
                        ),
                    });
                    self.current_span = prev_span;
                    return None;
                }
                Some(e.name.clone())
            }
            (None, Some(actual)) => Some(actual),
            (None, None) => {
                if !matches!(ty, Type::Unknown | Type::Error | Type::GenericParam(..)) {
                    self.report(TypeError::Other {
                        message: format!(
                            "enum pattern `{}` does not match type `{}`",
                            variant.name,
                            ty.name()
                        ),
                    });
                } else {
                    self.report(TypeError::Other {
                        message: format!(
                            "cannot infer enum type for pattern `{}`",
                            variant.name
                        ),
                    });
                }
                self.current_span = prev_span;
                return None;
            }
        };
        self.current_span = prev_span;
        resolved
    }

    fn bind_pattern(&mut self, pattern: &Node<Pattern>, ty: &Type) {
        let prev_span = self.current_span.clone();
        self.current_span = Some(pattern.span.clone());
        match &pattern.node {
            Pattern::Ident(ident) => {
                self.env.insert_variable(ident.name.clone(), ty.clone(), self.current_phase.clone());
            }
            Pattern::Wildcard | Pattern::Literal(_) => {}
            Pattern::Tuple(patterns) => {
                match ty {
                    Type::Tuple(types) => {
                        if patterns.len() != types.len() {
                            self.report(TypeError::Other {
                                message: format!(
                                    "tuple pattern has {} elements, but type `{}` has {}",
                                    patterns.len(),
                                    ty.name(),
                                    types.len()
                                ),
                            });
                        }
                        for (pat, elem_ty) in patterns.iter().zip(types.iter()) {
                            self.bind_pattern(pat, elem_ty);
                        }
                    }
                    Type::Unknown | Type::Error | Type::GenericParam(..) => {
                        for pat in patterns {
                            self.bind_pattern(pat, &Type::Unknown);
                        }
                    }
                    _ => {
                        self.report(TypeError::Other {
                            message: format!(
                                "tuple pattern does not match type `{}`",
                                ty.name()
                            ),
                        });
                    }
                }
            }
            Pattern::Array(patterns) => match ty {
                Type::Array(elem, len) => {
                    if patterns.len() != *len {
                        self.report(TypeError::Other {
                            message: format!(
                                "array pattern has {} elements, but type `{}` has {}",
                                patterns.len(),
                                ty.name(),
                                len
                            ),
                        });
                    }
                    for pat in patterns {
                        self.bind_pattern(pat, elem);
                    }
                }
                Type::Unknown | Type::Error | Type::GenericParam(..) => {
                    for pat in patterns {
                        self.bind_pattern(pat, &Type::Unknown);
                    }
                }
                _ => {
                    self.report(TypeError::Other {
                        message: format!(
                            "array pattern does not match type `{}`",
                            ty.name()
                        ),
                    });
                }
            },
            Pattern::Struct(ident, fields) => {
                let struct_name = ident.name.clone();
                let declared = self.struct_fields.get(&struct_name).cloned();
                let type_ok = match ty {
                    Type::Named(actual) => actual == &struct_name,
                    Type::Unknown | Type::Error | Type::GenericParam(..) => true,
                    _ => false,
                };
                if !type_ok {
                    self.report(TypeError::Other {
                        message: format!(
                            "struct pattern `{}` does not match type `{}`",
                            struct_name,
                            ty.name()
                        ),
                    });
                } else if declared.is_none() {
                    self.report(TypeError::UndefinedType {
                        name: struct_name.clone(),
                    });
                } else {
                    let declared = declared.unwrap();
                    let mut seen: Vec<String> = Vec::new();
                    for (field_name, sub_pattern) in fields {
                        let fname = field_name.name.clone();
                        if seen.iter().any(|n| n == &fname) {
                            self.current_span = Some(field_name.span.clone());
                            self.report(TypeError::Other {
                                message: format!(
                                    "duplicate field `{}` in struct pattern `{}`",
                                    fname, struct_name
                                ),
                            });
                        } else {
                            seen.push(fname.clone());
                        }
                        if let Some((_, field_ty)) = declared.iter().find(|(n, _)| n == &fname) {
                            let field_ty = field_ty.clone();
                            match sub_pattern {
                                Some(sub) => self.bind_pattern(sub, &field_ty),
                                None => {
                                    self.current_span = Some(field_name.span.clone());
                                    self.env.insert_variable(
                                        fname.clone(),
                                        field_ty,
                                        self.current_phase.clone(),
                                    );
                                }
                            }
                        } else {
                            self.current_span = Some(field_name.span.clone());
                            self.report(TypeError::Other {
                                message: format!(
                                    "unknown field `{}` in struct pattern `{}`",
                                    fname, struct_name
                                ),
                            });
                        }
                    }
                    for (expected_name, _) in &declared {
                        if !seen.iter().any(|n| n == expected_name) {
                            self.current_span = Some(pattern.span.clone());
                            self.report(TypeError::Other {
                                message: format!(
                                    "missing field `{}` in struct pattern `{}`",
                                    expected_name, struct_name
                                ),
                            });
                        }
                    }
                }
            }
            Pattern::EnumVariant { enum_name, variant, fields } => {
                let resolved = self.resolve_pattern_enum(enum_name, variant, ty, &pattern.span);
                if let Some(ename) = resolved {
                    let shape = self
                        .enum_variants
                        .get(&ename)
                        .and_then(|variants| variants.iter().find(|(n, _)| n == &variant.name))
                        .map(|(_, shape)| shape.clone());
                    match shape {
                        None => {
                            self.current_span = Some(variant.span.clone());
                            self.report(TypeError::UndefinedType {
                                name: format!("{}::{}", ename, variant.name),
                            });
                        }
                        Some(EnumVariantShape::Tuple(types)) => {
                            if fields.len() != types.len() {
                                self.current_span = Some(variant.span.clone());
                                self.report(TypeError::Other {
                                    message: format!(
                                        "enum variant `{}::{}` expects {} fields, got {}",
                                        ename,
                                        variant.name,
                                        types.len(),
                                        fields.len()
                                    ),
                                });
                            }
                            for (pat, field_ty) in fields.iter().zip(types.iter()) {
                                self.bind_pattern(pat, field_ty);
                            }
                        }
                        Some(EnumVariantShape::Struct(_)) => {
                            self.current_span = Some(variant.span.clone());
                            self.report(TypeError::Other {
                                message: format!(
                                    "enum variant `{}::{}` is a struct variant and requires named fields",
                                    ename, variant.name
                                ),
                            });
                        }
                        Some(EnumVariantShape::Unit) => {
                            if !fields.is_empty() {
                                self.current_span = Some(variant.span.clone());
                                self.report(TypeError::Other {
                                    message: format!(
                                        "enum variant `{}::{}` expects 0 fields, got {}",
                                        ename,
                                        variant.name,
                                        fields.len()
                                    ),
                                });
                            }
                        }
                    }
                }
            }
            Pattern::EnumStructVariant { enum_name, variant, fields } => {
                let resolved = self.resolve_pattern_enum(enum_name, variant, ty, &pattern.span);
                if let Some(ename) = resolved {
                    let shape = self
                        .enum_variants
                        .get(&ename)
                        .and_then(|variants| variants.iter().find(|(n, _)| n == &variant.name))
                        .map(|(_, shape)| shape.clone());
                    match shape {
                        None => {
                            self.current_span = Some(variant.span.clone());
                            self.report(TypeError::UndefinedType {
                                name: format!("{}::{}", ename, variant.name),
                            });
                        }
                        Some(EnumVariantShape::Struct(declared)) => {
                            let mut seen: Vec<String> = Vec::new();
                            for (field_name, sub_pattern) in fields {
                                let fname = field_name.name.clone();
                                if seen.iter().any(|n| n == &fname) {
                                    self.current_span = Some(field_name.span.clone());
                                    self.report(TypeError::Other {
                                        message: format!(
                                            "duplicate field `{}` in enum variant pattern `{}::{}`",
                                            fname, ename, variant.name
                                        ),
                                    });
                                } else {
                                    seen.push(fname.clone());
                                }
                                if let Some((_, field_ty)) =
                                    declared.iter().find(|(n, _)| n == &fname)
                                {
                                    let field_ty = field_ty.clone();
                                    match sub_pattern {
                                        Some(sub) => self.bind_pattern(sub, &field_ty),
                                        None => {
                                            self.current_span = Some(field_name.span.clone());
                                            self.env.insert_variable(
                                                fname.clone(),
                                                field_ty,
                                                self.current_phase.clone(),
                                            );
                                        }
                                    }
                                } else {
                                    self.current_span = Some(field_name.span.clone());
                                    self.report(TypeError::Other {
                                        message: format!(
                                            "unknown field `{}` in enum variant pattern `{}::{}`",
                                            fname, ename, variant.name
                                        ),
                                    });
                                }
                            }
                            for (expected_name, _) in &declared {
                                if !seen.iter().any(|n| n == expected_name) {
                                    self.current_span = Some(pattern.span.clone());
                                    self.report(TypeError::Other {
                                        message: format!(
                                            "missing field `{}` in enum variant pattern `{}::{}`",
                                            expected_name, ename, variant.name
                                        ),
                                    });
                                }
                            }
                        }
                        Some(_) => {
                            self.current_span = Some(variant.span.clone());
                            self.report(TypeError::Other {
                                message: format!(
                                    "enum variant `{}::{}` is not a struct variant",
                                    ename, variant.name
                                ),
                            });
                        }
                    }
                }
            }
            Pattern::Or(_) => {
                // Simplified: or-pattern bindings are not supported yet.
            }
        }
        self.current_span = prev_span;
    }

    /// Check a tuple expression.
    fn check_tuple_expr(&mut self, elements: &[Node<Expr>]) -> Type {
        let types: Vec<Type> = elements.iter().map(|e| self.check_expr(&e.node)).collect();
        Type::Tuple(types)
    }

    /// Check an array expression.
    fn check_array_expr(&mut self, elements: &[Node<Expr>]) -> Type {
        if elements.is_empty() {
            return Type::Array(Box::new(Type::Unknown), 0);
        }
        let first_type = self.check_expr(&elements[0].node);
        for elem in &elements[1..] {
            let elem_type = self.check_expr(&elem.node);
            if !types_compatible(&first_type, &elem_type) {
                self.report(TypeError::type_mismatch(
                    first_type.name(),
                    elem_type.name(),
                    "array elements",
                ));
            }
        }
        Type::Array(Box::new(first_type), elements.len())
    }

    /// Check a closure expression.
    fn check_closure_expr(&mut self, closure: &ClosureExpr) -> Type {
        self.env.enter_scope();

        let param_types: Vec<Type> = closure
            .params
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let ty = closure
                    .param_types
                    .get(i)
                    .and_then(|t| t.as_ref())
                    .map(|t| self.ast_type_to_type(&t.node))
                    .unwrap_or(Type::Unknown);
                self.env.insert_variable(p.name.clone(), ty.clone(), None);
                ty
            })
            .collect();

        let return_type = self.check_expr(&closure.body.node);

        self.env.exit_scope();

        Type::Function(param_types, Box::new(return_type))
    }

    /// Check a struct literal expression.
    fn check_struct_literal_expr(&mut self, struct_lit: &StructLiteralExpr) -> Type {
        let struct_name = struct_lit.name.name.clone();
        let declared = self.struct_fields.get(&struct_name).cloned();
        if self.env.lookup_type(&struct_name).is_none() || declared.is_none() {
            self.report(TypeError::UndefinedType {
                name: struct_name.clone(),
            });
            for (_field_name, field_expr) in &struct_lit.fields {
                let _ = self.check_expr(&field_expr.node);
            }
            return Type::Error;
        }
        let declared = declared.unwrap();
        let prev_span = self.current_span.clone();
        let mut seen: Vec<String> = Vec::new();
        for (field_name, field_expr) in &struct_lit.fields {
            let fname = field_name.name.clone();
            self.current_span = Some(field_name.span.clone());
            if seen.iter().any(|n| n == &fname) {
                self.report(TypeError::Other {
                    message: format!("duplicate field `{}` in struct `{}`", fname, struct_name),
                });
            } else {
                seen.push(fname.clone());
            }
            let field_ty = self.check_expr(&field_expr.node);
            if let Some((_, expected)) = declared.iter().find(|(n, _)| n == &fname) {
                if !types_compatible(&field_ty, expected) {
                    self.report(TypeError::Other {
                        message: format!(
                            "field `{}` of `{}` has wrong type: expected `{}`, but found `{}`",
                            fname,
                            struct_name,
                            expected.name(),
                            field_ty.name()
                        ),
                    });
                }
            } else {
                self.report(TypeError::Other {
                    message: format!(
                        "unknown field `{}` in struct `{}`",
                        fname, struct_name
                    ),
                });
            }
        }
        for (expected_name, _) in &declared {
            if !seen.iter().any(|n| n == expected_name) {
                self.current_span = prev_span.clone();
                self.report(TypeError::Other {
                    message: format!(
                        "missing field `{}` in struct `{}`",
                        expected_name, struct_name
                    ),
                });
            }
        }
        self.current_span = prev_span;
        Type::Named(struct_name)
    }

    /// Check an enum struct-variant literal expression.
    fn check_enum_struct_literal_expr(&mut self, enum_lit: &EnumStructLiteralExpr) -> Type {
        let enum_name = enum_lit.enum_name.name.clone();
        let variant_name = enum_lit.variant.name.clone();
        let shape = self
            .enum_variants
            .get(&enum_name)
            .and_then(|variants| variants.iter().find(|(n, _)| n == &variant_name))
            .map(|(_, shape)| shape.clone());

        let declared = match shape {
            None => {
                let prev_span = self.current_span.clone();
                self.current_span = Some(enum_lit.variant.span.clone());
                if self.enum_variants.contains_key(&enum_name) {
                    self.report(TypeError::UndefinedType {
                        name: format!("{}::{}", enum_name, variant_name),
                    });
                } else {
                    self.report(TypeError::UndefinedType {
                        name: enum_name.clone(),
                    });
                }
                self.current_span = prev_span;
                for (_, field_expr) in &enum_lit.fields {
                    let _ = self.check_expr(&field_expr.node);
                }
                return Type::Error;
            }
            Some(EnumVariantShape::Struct(fields)) => fields,
            Some(_) => {
                let prev_span = self.current_span.clone();
                self.current_span = Some(enum_lit.variant.span.clone());
                self.report(TypeError::Other {
                    message: format!(
                        "enum variant `{}::{}` is not a struct variant",
                        enum_name, variant_name
                    ),
                });
                self.current_span = prev_span;
                for (_, field_expr) in &enum_lit.fields {
                    let _ = self.check_expr(&field_expr.node);
                }
                return Type::Named(enum_name);
            }
        };

        let prev_span = self.current_span.clone();
        let mut seen: Vec<String> = Vec::new();
        for (field_name, field_expr) in &enum_lit.fields {
            let fname = field_name.name.clone();
            self.current_span = Some(field_name.span.clone());
            if seen.iter().any(|n| n == &fname) {
                self.report(TypeError::Other {
                    message: format!(
                        "duplicate field `{}` in enum variant `{}::{}`",
                        fname, enum_name, variant_name
                    ),
                });
            } else {
                seen.push(fname.clone());
            }
            let field_ty = self.check_expr(&field_expr.node);
            if let Some((_, expected)) = declared.iter().find(|(n, _)| n == &fname) {
                if !types_compatible(&field_ty, expected) {
                    self.report(TypeError::Other {
                        message: format!(
                            "field `{}` of `{}::{}` has wrong type: expected `{}`, but found `{}`",
                            fname,
                            enum_name,
                            variant_name,
                            expected.name(),
                            field_ty.name()
                        ),
                    });
                }
            } else {
                self.report(TypeError::Other {
                    message: format!(
                        "unknown field `{}` in enum variant `{}::{}`",
                        fname, enum_name, variant_name
                    ),
                });
            }
        }
        for (expected_name, _) in &declared {
            if !seen.iter().any(|n| n == expected_name) {
                self.current_span = prev_span.clone();
                self.report(TypeError::Other {
                    message: format!(
                        "missing field `{}` in enum variant `{}::{}`",
                        expected_name, enum_name, variant_name
                    ),
                });
            }
        }
        self.current_span = prev_span;
        Type::Named(enum_name)
    }

    /// Check a field access expression.
    fn check_field_access(&mut self, obj: &Node<Expr>, field: &Ident) -> Type {
        let obj_type = self.check_expr(&obj.node);
        if let Type::Named(name) = &obj_type {
            if let Some(fields) = self.struct_fields.get(name) {
                if let Some((_, ty)) = fields.iter().find(|(n, _)| n == &field.name) {
                    return ty.clone();
                }
            }
        }
        Type::Unknown
    }

    /// Check a tuple field access expression.
    fn check_tuple_field_access(&mut self, obj: &Node<Expr>, idx: usize) -> Type {
        let obj_type = self.check_expr(&obj.node);
        if let Type::Tuple(types) = &obj_type {
            if idx < types.len() {
                return types[idx].clone();
            }
        }
        self.report_and_return_error(TypeError::Other {
            message: format!("Cannot access tuple field {} on type `{}`", idx, obj_type.name()),
        })
    }

    /// Check an index expression.
    fn check_index_expr(&mut self, obj: &Node<Expr>, index: &Node<Expr>) -> Type {
        let obj_type = self.check_expr(&obj.node);
        let index_type = self.check_expr(&index.node);

        if !index_type.is_integer() {
            self.report(TypeError::IncompatibleUnaryOp {
                op: "index".to_string(),
                operand: index_type.name(),
            });
        }

        match &obj_type {
            Type::Array(elem_type, _) | Type::Slice(elem_type) => (**elem_type).clone(),
            Type::Named(_) => Type::Unknown, // Could be a custom indexable type
            _ => self.report_and_return_error(TypeError::Other {
                message: format!("Type `{}` is not indexable", obj_type.name()),
            }),
        }
    }

    fn check_path_expr(&mut self, path: &[Ident]) -> Type {
        if path.len() == 2 {
            let enum_name = &path[0].name;
            let variant_name = &path[1].name;
            if let Some(variants) = self.enum_variants.get(enum_name) {
                if let Some((_, shape)) = variants.iter().find(|(n, _)| n == variant_name) {
                    match shape {
                        EnumVariantShape::Unit => return Type::Named(enum_name.clone()),
                        _ => {
                            self.report(TypeError::Other {
                                message: format!(
                                    "enum variant `{}::{}` requires constructor arguments",
                                    enum_name, variant_name
                                ),
                            });
                        }
                    }
                } else {
                    self.report(TypeError::UndefinedType {
                        name: format!("{}::{}", enum_name, variant_name),
                    });
                }
            } else {
                self.report(TypeError::UndefinedType {
                    name: enum_name.clone(),
                });
            }
        } else if path.len() == 1 {
            return self.check_ident_expr(&path[0]);
        } else {
            self.report(TypeError::Other {
                message: format!(
                    "unsupported path `{}`",
                    path.iter().map(|i| i.name.as_str()).collect::<Vec<_>>().join("::")
                ),
            });
        }
        Type::Error
    }

    /// Check a function call expression.
    fn check_call_expr(&mut self, call: &CallExpr) -> Type {
        // MultiVector geometric-algebra built-ins: handled directly (they are the
        // phase/fold carrier ops), typed here so they need not live in the env.
        // - multivector(e1,e2,e3,e4,scalar) -> MultiVector (observable part)
        // - geo_product(a, b) -> MultiVector
        // - mv_reverse(a) -> MultiVector
        // - mv_mix_key(mv, key) -> MultiVector
        // - mv_project_scalar / mv_scalar / mv_g0(a) -> f64 (observable scalar)
        if let Expr::Path(path) = &call.function.node {
            if path.len() == 2 {
                let enum_name = path[0].name.clone();
                let variant_name = path[1].name.clone();
                if let Some(variants) = self.enum_variants.get(&enum_name).cloned() {
                    if let Some((_, shape)) = variants.iter().find(|(n, _)| n == &variant_name) {
                        match shape {
                            EnumVariantShape::Tuple(expected) => {
                                if call.args.len() != expected.len() {
                                    self.report(TypeError::ArgumentCountMismatch {
                                        function: format!("{}::{}", enum_name, variant_name),
                                        expected: expected.len(),
                                        actual: call.args.len(),
                                    });
                                }
                                for (i, (arg, expected_ty)) in
                                    call.args.iter().zip(expected.iter()).enumerate()
                                {
                                    let arg_ty = self.check_expr(&arg.node);
                                    if !types_compatible(&arg_ty, expected_ty) {
                                        self.report(TypeError::ArgumentTypeMismatch {
                                            function: format!("{}::{}", enum_name, variant_name),
                                            position: i,
                                            expected: expected_ty.name(),
                                            actual: arg_ty.name(),
                                        });
                                    }
                                }
                                return Type::Named(enum_name);
                            }
                            EnumVariantShape::Struct(fields) => {
                                if call.args.len() != fields.len() {
                                    self.report(TypeError::ArgumentCountMismatch {
                                        function: format!("{}::{}", enum_name, variant_name),
                                        expected: fields.len(),
                                        actual: call.args.len(),
                                    });
                                }
                                for arg in &call.args {
                                    let _ = self.check_expr(&arg.node);
                                }
                                return Type::Named(enum_name);
                            }
                            EnumVariantShape::Unit => {
                                self.report(TypeError::ArgumentCountMismatch {
                                    function: format!("{}::{}", enum_name, variant_name),
                                    expected: 0,
                                    actual: call.args.len(),
                                });
                                return Type::Named(enum_name);
                            }
                        }
                    } else {
                        self.report(TypeError::UndefinedType {
                            name: format!("{}::{}", enum_name, variant_name),
                        });
                        return Type::Error;
                    }
                }
            }
        }

        if let Expr::Ident(ident) = &call.function.node {
            match ident.name.as_str() {
                "multivector" | "geo_product" | "mv_reverse" | "mv_mix_key" => {
                    for arg in &call.args {
                        let _ = self.check_expr(&arg.node);
                    }
                    return Type::Named("MultiVector".to_string());
                }
                "mv_project_scalar" | "mv_scalar" | "mv_g0" | "mv_grade0" => {
                    for arg in &call.args {
                        let _ = self.check_expr(&arg.node);
                    }
                    return Type::F64;
                }
                // ─── Self-contained 4D phase-runtime builtins ───
                "phase_transition" | "phase_write" | "phase_read" | "phase_get"
                | "phase_has" | "phase_clear" | "phase_reset" => {
                    for arg in &call.args {
                        let _ = self.check_expr(&arg.node);
                    }
                    return Type::U64;
                }
                "fold_scalar" => {
                    for arg in &call.args {
                        let _ = self.check_expr(&arg.node);
                    }
                    return Type::U64; // folded form
                }
                "unfold_scalar" | "folded_observe" => {
                    for arg in &call.args {
                        let _ = self.check_expr(&arg.node);
                    }
                    return Type::F64;
                }
                "fold_mv" | "unfold_mv" => {
                    for arg in &call.args {
                        let _ = self.check_expr(&arg.node);
                    }
                    return Type::Named("MultiVector".to_string());
                }
                "u64_to_f64" => {
                    for arg in &call.args {
                        let _ = self.check_expr(&arg.node);
                    }
                    return Type::F64;
                }
                // ─── Minimal stdout primitive ───
                "emit_u64" | "emit_str" | "emit_line" | "emit_stderr" | "exit" | "panic" | "assert" => {
                    for arg in &call.args {
                        let _ = self.check_expr(&arg.node);
                    }
                    return Type::Unit;
                }
                "args_count" | "now_ns" | "min_u64" | "max_u64" | "str_len" => {
                    return Type::U64;
                }
                "sqrt" | "abs_f64" | "sin" | "cos" => {
                    for arg in &call.args {
                        let _ = self.check_expr(&arg.node);
                    }
                    return Type::F64;
                }
                "str_eq" => {
                    for arg in &call.args {
                        let _ = self.check_expr(&arg.node);
                    }
                    return Type::Bool;
                }
                "str_concat" | "read_file" => {
                    for arg in &call.args {
                        let _ = self.check_expr(&arg.node);
                    }
                    return Type::String;
                }
                "write_file" => {
                    for arg in &call.args {
                        let _ = self.check_expr(&arg.node);
                    }
                    return Type::U64;
                }
                "file_exists" => {
                    for arg in &call.args {
                        let _ = self.check_expr(&arg.node);
                    }
                    return Type::Bool;
                }
                "args_get" => {
                    for arg in &call.args {
                        let _ = self.check_expr(&arg.node);
                    }
                    return Type::String;
                }
                // ─── Experimental localhost HTTP framing (PhaseServer) ───
                "http_listen" | "http_accept" | "http_method" | "http_path"
                | "http_req_phase" | "http_body_u64" | "http_respond"
                | "http_handle_next" | "http_fold_put" | "http_fold_has"
                | "http_fold_get" | "http_fold_phase" => {
                    for arg in &call.args {
                        let _ = self.check_expr(&arg.node);
                    }
                    return Type::U64;
                }
                _ => { /* fall through */ }
            }
        }

        // Check if calling a known function name first, so that function
        // identifiers aren't misreported as undefined variables.
        if let Expr::Ident(ident) = &call.function.node {
            if let Some((param_types, return_type, fn_phase)) =
                self.env.lookup_function(&ident.name)
            {
                // Check argument count
                if call.args.len() != param_types.len() {
                    self.report(TypeError::ArgumentCountMismatch {
                        function: ident.name.clone(),
                        expected: param_types.len(),
                        actual: call.args.len(),
                    });
                }

                // Check argument types
                for (i, (arg, expected_type)) in
                    call.args.iter().zip(param_types.iter()).enumerate()
                {
                    let arg_type = self.check_expr(&arg.node);
                    if !types_compatible(&arg_type, expected_type) {
                        self.report(TypeError::ArgumentTypeMismatch {
                            function: ident.name.clone(),
                            position: i,
                            expected: expected_type.name(),
                            actual: arg_type.name(),
                        });
                    }
                }

                // Check phase compatibility
                if let Some(fn_phase_id) = &fn_phase {
                    if let Some(current) = &self.current_phase {
                        if !phases_overlap(current, fn_phase_id) {
                            self.report(TypeError::PhaseMismatch {
                                expected_phase: format!("{:?}", fn_phase_id),
                                actual_phase: format!("{:?}", current),
                                context: format!("calling function `{}`", ident.name),
                            });
                        }
                    }
                }

                return return_type.unwrap_or(Type::Unit);
            }
        }

        let func_type = self.check_expr(&call.function.node);

        // If we can't resolve the function, try to use the function type
        match func_type {
            Type::Function(_param_types, return_type) => *return_type,
            _ => self.report_and_return_error(TypeError::Other {
                message: format!("Type `{}` is not callable", func_type.name()),
            }),
        }
    }

    /// Check a method call expression.
    fn check_method_call(
        &mut self,
        obj: &Node<Expr>,
        method: &Ident,
        args: &[Node<Expr>],
    ) -> Type {
        let obj_type = self.check_expr(&obj.node);
        if let Type::Named(type_name) = &obj_type {
            if let Some(methods) = self.impl_methods.get(type_name).cloned() {
                if let Some((param_types, ret)) = methods.get(&method.name) {
                    let skip_self = 1; // first parameter is the receiver
                    let expected_args = param_types.len().saturating_sub(skip_self);
                    if args.len() != expected_args {
                        self.report(TypeError::ArgumentCountMismatch {
                            function: format!("{}.{}", type_name, method.name),
                            expected: expected_args,
                            actual: args.len(),
                        });
                    }
                    for (i, arg) in args.iter().enumerate() {
                        let arg_ty = self.check_expr(&arg.node);
                        if let Some(expected) = param_types.get(i + skip_self) {
                            if !types_compatible(&arg_ty, expected) {
                                self.report(TypeError::ArgumentTypeMismatch {
                                    function: format!("{}.{}", type_name, method.name),
                                    position: i,
                                    expected: expected.name(),
                                    actual: arg_ty.name(),
                                });
                            }
                        }
                    }
                    return ret.clone().unwrap_or(Type::Unit);
                }
            }
        }
        for arg in args {
            let _ = self.check_expr(&arg.node);
        }
        Type::Unknown
    }

    // ========================================================================
    // 4D-Specific Expression Checking
    // ========================================================================

    /// Check a superposition expression.
    fn check_superpose_expr(&mut self, superpose: &SuperposeExpr) -> Type {
        if superpose.expressions.is_empty() {
            return Type::Unit;
        }

        let mut types: Vec<Type> = Vec::new();
        for expr in &superpose.expressions {
            types.push(self.check_expr(&expr.node));
        }

        // All branches of a superposition should have compatible types.
        // Codegen collapses with deterministic `+`, so the expression type is
        // the shared branch type (not an opaque Superposition wrapper).
        let first = types[0].clone();
        for (i, ty) in types.iter().enumerate().skip(1) {
            if !types_compatible(&first, ty) {
                self.report(TypeError::type_mismatch(
                    first.name(),
                    ty.name(),
                    &format!("superpose branch {}", i),
                ));
            }
        }

        first
    }

    /// Check a labeled superposition expression.
    fn check_superpose_labeled_expr(&mut self, labeled: &SuperposeLabeledExpr) -> Type {
        if labeled.branches.is_empty() {
            return Type::Unit;
        }

        let mut types: Vec<Type> = Vec::new();
        for (phase, expr) in &labeled.branches {
            // Validate the phase
            if let Err(reason) = phase.validate() {
                self.report(TypeError::InvalidPhaseAnnotation {
                    phase: phase.clone(),
                    reason,
                });
            }

            // Check the branch expression (evaluated under that phase at runtime).
            let ty = self.check_expr(&expr.node);
            types.push(ty);
        }

        // Labeled superpose also collapses with `+` after per-phase evaluation,
        // so the result type is the shared branch payload type.
        let first = types[0].clone();
        for (i, ty) in types.iter().enumerate().skip(1) {
            if !types_compatible(&first, ty) {
                self.report(TypeError::type_mismatch(
                    first.name(),
                    ty.name(),
                    &format!("labeled superpose branch {}", i),
                ));
            }
        }

        first
    }

    /// Check a fold expression.
    fn check_fold_expr(&mut self, fold: &FoldExpr) -> Type {
        // Validate the target phase
        if let Err(reason) = fold.target_phase.validate() {
            self.report(TypeError::InvalidPhaseAnnotation {
                phase: fold.target_phase.clone(),
                reason,
            });
        }

        let data_type = self.check_expr(&fold.data.node);

        // Certain types cannot be folded
        if data_type == Type::Unit || data_type == Type::Error {
            self.report(TypeError::CannotFold {
                ty: data_type.name(),
            });
        }

        Type::Folded(Box::new(data_type))
    }

    /// Check an unfold expression.
    fn check_unfold_expr(&mut self, unfold: &UnfoldExpr) -> Type {
        let folded_type = self.check_expr(&unfold.folded_data.node);

        match &folded_type {
            Type::Folded(inner) => (**inner).clone(),
            _ => {
                self.report(TypeError::CannotUnfold {
                    ty: folded_type.name(),
                });
                Type::Error
            }
        }
    }

    /// Check a transition expression: `expr ->@Phase(n)`
    fn check_transition_expr(&mut self, transition: &TransitionExpr) -> Type {
        // Validate the target phase
        if let Err(reason) = transition.target_phase.validate() {
            self.report(TypeError::InvalidPhaseAnnotation {
                phase: transition.target_phase.clone(),
                reason,
            });
        }

        let expr_type = self.check_expr(&transition.expr.node);

        // Check that the transition is valid from the current phase context
        if let Some(current) = &self.current_phase {
            if !is_transition_valid(current, &transition.target_phase) {
                self.report(TypeError::UnreachablePhase {
                    from_phase: format!("{:?}", current),
                    to_phase: format!("{:?}", transition.target_phase),
                });
            }
        }

        // The result type is the expression type tagged with the target phase
        Type::PhaseSpecific(Box::new(expr_type), transition.target_phase.clone())
    }

    /// Check a `current_phase()` expression.
    fn check_current_phase_expr(&self) -> Type {
        // Returns the current phase ID as a type-level value
        Type::U32 // Phase IDs are represented as u32
    }

    // ========================================================================
    // 4D-Specific Statement Checking
    // ========================================================================

    fn check_fold_phase_stmt(&mut self, fold: &FoldPhaseStmt) -> Type {
        // Validate phase
        if let Err(reason) = fold.target_phase.validate() {
            self.report(TypeError::InvalidPhaseAnnotation {
                phase: fold.target_phase.clone(),
                reason,
            });
        }

        let _source_type = self.check_expr(&fold.source.node);
        Type::Unit
    }

    fn check_unfold_phase_stmt(&mut self, unfold: &UnfoldPhaseStmt) -> Type {
        let folded_type = self.check_expr(&unfold.folded_expr.node);

        let inner_type = match &folded_type {
            Type::Folded(inner) => (**inner).clone(),
            _ => {
                self.report(TypeError::CannotUnfold {
                    ty: folded_type.name(),
                });
                Type::Error
            }
        };

        if let Some(var) = &unfold.target_var {
            self.env.insert_variable(var.name.clone(), inner_type, self.current_phase.clone());
        }

        Type::Unit
    }

    fn check_jump_phase_stmt(&mut self, jump: &JumpPhaseStmt) -> Type {
        if let Err(reason) = jump.target_phase.validate() {
            self.report(TypeError::InvalidPhaseAnnotation {
                phase: jump.target_phase.clone(),
                reason,
            });
        }

        if let Some(condition) = &jump.condition {
            let cond_type = self.check_expr(&condition.node);
            self.expect_type(&cond_type, &Type::Bool, "jump phase condition");
        }

        // Update the current phase context
        self.current_phase = Some(jump.target_phase.clone());

        Type::Unit
    }

    fn check_continue_phase_stmt(&mut self, cont: &ContinuePhaseStmt) -> Type {
        if let Err(reason) = cont.target_phase.validate() {
            self.report(TypeError::InvalidPhaseAnnotation {
                phase: cont.target_phase.clone(),
                reason,
            });
        }

        // Check phase compatibility
        if let Some(current) = &self.current_phase {
            if !phases_overlap(current, &cont.target_phase) {
                self.report(TypeError::PhaseIncompatibility {
                    phase_a: format!("{:?}", current),
                    phase_b: format!("{:?}", cont.target_phase),
                    context: "continue phase".to_string(),
                });
            }
        }

        Type::Unit
    }

    fn check_assert_phase_stmt(&mut self, assert: &AssertPhaseStmt) -> Type {
        if let Err(reason) = assert.expected_phase.validate() {
            self.report(TypeError::InvalidPhaseAnnotation {
                phase: assert.expected_phase.clone(),
                reason,
            });
        }

        let cond_type = self.check_expr(&assert.condition.node);
        self.expect_type(&cond_type, &Type::Bool, "assert_phase condition");

        Type::Unit
    }

    // ========================================================================
    // Helpers
    // ========================================================================

    /// Convert an AST type expression to our internal Type.
    fn ast_type_to_type(&self, type_expr: &TypeExpr) -> Type {
        match type_expr {
            TypeExpr::Named(ident) => {
                // Check if it's a known primitive type
                match ident.name.as_str() {
                    "i8" => Type::I8,
                    "i16" => Type::I16,
                    "i32" => Type::I32,
                    "i64" => Type::I64,
                    "u8" => Type::U8,
                    "u16" => Type::U16,
                    "u32" => Type::U32,
                    "u64" => Type::U64,
                    "f32" => Type::F32,
                    "f64" => Type::F64,
                    "bool" => Type::Bool,
                    "char" => Type::Char,
                    "str" => Type::String,
                    "String" => Type::String,
                    "()" => Type::Unit,
                    _ => {
                        // Check if it's a generic parameter or a user-defined type
                        if let Some(ty) = self.env.lookup_generic(&ident.name) {
                            ty
                        } else if self.env.lookup_type(&ident.name).is_some() {
                            Type::Named(ident.name.clone())
                        } else {
                            // Unknown type — will be reported as error during checking
                            Type::Unknown
                        }
                    }
                }
            }
            TypeExpr::Generic(base, args) => {
                let base_type = self.ast_type_to_type(&base.node);
                let arg_types: Vec<Type> = args.iter().map(|a| self.ast_type_to_type(&a.node)).collect();

                // Handle special generic types
                match &base_type {
                    Type::Named(name) if name == "Vec" && arg_types.len() == 1 => {
                        return Type::Named(format!("Vec<{}>", arg_types[0].name()));
                    }
                    Type::Named(name) if name == "HashMap" && arg_types.len() == 2 => {
                        return Type::Named(format!(
                            "HashMap<{}, {}>",
                            arg_types[0].name(),
                            arg_types[1].name()
                        ));
                    }
                    _ => {}
                }

                // Generic instantiation or unknown generic
                Type::Named(format!("{}<{}>", base_type.name(), arg_types.iter().map(|t| t.name()).collect::<Vec<_>>().join(", ")))
            }
            TypeExpr::Reference(inner) => {
                Type::Reference(Box::new(self.ast_type_to_type(&inner.node)))
            }
            TypeExpr::MutReference(inner) => {
                Type::MutableReference(Box::new(self.ast_type_to_type(&inner.node)))
            }
            TypeExpr::Array(inner, size) => {
                Type::Array(Box::new(self.ast_type_to_type(&inner.node)), *size)
            }
            TypeExpr::Slice(inner) => {
                Type::Slice(Box::new(self.ast_type_to_type(&inner.node)))
            }
            TypeExpr::Tuple(types) => {
                Type::Tuple(types.iter().map(|t| self.ast_type_to_type(&t.node)).collect())
            }
            TypeExpr::Function(params, ret) => {
                let param_types: Vec<Type> = params
                    .iter()
                    .map(|p| self.ast_type_to_type(&p.node))
                    .collect();
                Type::Function(param_types, Box::new(self.ast_type_to_type(&ret.node)))
            }
            TypeExpr::ConstrainedGeneric(base, constraints) => {
                let base_type = self.ast_type_to_type(&base.node);
                let constraint_list: Vec<TypeBound> = constraints
                    .iter()
                    .map(|c| TypeBound::new(c.node.trait_name.name.clone()))
                    .collect();
                if let Type::GenericParam(name, _) = &base_type {
                    Type::GenericParam(name.clone(), constraint_list)
                } else {
                    base_type
                }
            }

            // 4D-specific type expressions
            TypeExpr::PhaseSpecific(inner, phase) => {
                let inner_type = self.ast_type_to_type(&inner.node);
                Type::PhaseSpecific(Box::new(inner_type), phase.clone())
            }
            TypeExpr::Superposition(types) => {
                Type::Superposition(
                    types.iter().map(|t| self.ast_type_to_type(&t.node)).collect(),
                )
            }
            TypeExpr::Folded(inner) => {
                Type::Folded(Box::new(self.ast_type_to_type(&inner.node)))
            }
            TypeExpr::PhaseMap(key, value) => {
                Type::PhaseMap(
                    Box::new(self.ast_type_to_type(&key.node)),
                    Box::new(self.ast_type_to_type(&value.node)),
                )
            }
            TypeExpr::PhaseBoundedLifetime(_lifetime, phase) => {
                // Phase-bounded lifetimes are checked separately by the borrow checker
                // For the simple type checker, represent as the phase ID
                Type::PhaseSpecific(Box::new(Type::Unit), phase.clone())
            }

            // MultiVector carrier: treated as an opaque named type so it is
            // distinct from f64/u64 and never unifies with scalar arithmetic.
            TypeExpr::MultiVector => Type::Named("MultiVector".to_string()),
        }
    }

    /// Expect that a type matches an expected type; report an error if not.
    fn expect_type(&mut self, actual: &Type, expected: &Type, context: &str) {
        if !types_compatible(actual, expected) {
            self.report(TypeError::type_mismatch(
                expected.name(),
                actual.name(),
                context,
            ));
        }
    }

    /// Infer the element type from an iterable type.
    fn iter_element_type(&self, ty: &Type) -> Type {
        match ty {
            Type::Array(elem, _) | Type::Slice(elem) => (**elem).clone(),
            Type::Named(name) if name.starts_with("Vec<") => {
                // Simplified: extract inner type from Vec<T>
                Type::Unknown
            }
            _ => Type::Unknown,
        }
    }
}

// ============================================================================
// Standalone Helper Functions
// ============================================================================

/// Check if two types are compatible (can be used interchangeably).
pub fn types_compatible(a: &Type, b: &Type) -> bool {
    // If either is Unknown, allow it (inference will resolve later)
    if a == &Type::Unknown || b == &Type::Unknown {
        return true;
    }

    // If either is Error, allow it (cascading errors)
    if a == &Type::Error || b == &Type::Error {
        return true;
    }

    // Generic parameters are checked at instantiation/monomorphization.
    if matches!(a, Type::GenericParam(..)) || matches!(b, Type::GenericParam(..)) {
        return true;
    }

    // Exact match
    if a == b {
        return true;
    }

    // Numeric coercion: allow mixing integer and float types
    if a.is_numeric() && b.is_numeric() {
        return true;
    }

    // Structural compatibility
    match (a, b) {
        (Type::Tuple(types_a), Type::Tuple(types_b)) => {
            if types_a.len() != types_b.len() {
                return false;
            }
            types_a
                .iter()
                .zip(types_b.iter())
                .all(|(ta, tb)| types_compatible(ta, tb))
        }
        (Type::Array(elem_a, len_a), Type::Array(elem_b, len_b)) => {
            len_a == len_b && types_compatible(elem_a, elem_b)
        }
        (Type::Slice(elem_a), Type::Slice(elem_b)) => types_compatible(elem_a, elem_b),
        (Type::Reference(a), Type::Reference(b)) => types_compatible(a, b),
        (Type::Function(params_a, ret_a), Type::Function(params_b, ret_b)) => {
            params_a.len() == params_b.len()
                && params_a.iter().zip(params_b.iter()).all(|(a, b)| types_compatible(a, b))
                && types_compatible(ret_a, ret_b)
        }
        _ => false,
    }
}

/// Check if a transition from one phase to another is valid.
/// Transitions are valid between adjacent phases or within a phase range.
fn is_transition_valid(from: &PhaseId, to: &PhaseId) -> bool {
    match (from, to) {
        // Single to single: valid if adjacent
        (PhaseId::Single(f), PhaseId::Single(t)) => {
            // Allow same-phase transitions (no-op) and adjacent phases
            f == t || (f.abs_diff(*t) <= 1)
        }
        // Single to range: valid if the single phase is within or adjacent to the range
        (PhaseId::Single(f), PhaseId::Range(start, end)) => {
            f >= start && f < end || f.abs_diff(*start) <= 1 || f.abs_diff(*end) <= 1
        }
        // Range to single: valid if the single phase is within or adjacent to the range
        (PhaseId::Range(start, end), PhaseId::Single(t)) => {
            t >= start && t < end || t.abs_diff(*start) <= 1 || t.abs_diff(*end) <= 1
        }
        // Range to range: valid if they overlap or are adjacent
        (PhaseId::Range(s1, e1), PhaseId::Range(s2, e2)) => {
            phases_overlap(from, to) || s1.abs_diff(*e2) <= 1 || s2.abs_diff(*e1) <= 1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_types_compatible() {
        assert!(types_compatible(&Type::I32, &Type::I32));
        assert!(types_compatible(&Type::I32, &Type::F64)); // numeric coercion
        assert!(!types_compatible(&Type::I32, &Type::Bool));
        assert!(types_compatible(&Type::Unknown, &Type::I32));
        assert!(types_compatible(
            &Type::Tuple(vec![Type::I32, Type::Bool]),
            &Type::Tuple(vec![Type::I64, Type::Bool]),
        ));
    }

    #[test]
    fn test_phase_range_end_is_exclusive() {
        let r = PhaseId::Range(0, 3);
        assert!(r.contains(0));
        assert!(r.contains(1));
        assert!(r.contains(2));
        assert!(!r.contains(3));
        assert!(phases_overlap(&PhaseId::Single(2), &r));
        assert!(!phases_overlap(&PhaseId::Single(3), &r));
    }

    #[test]
    fn test_transition_valid() {
        assert!(is_transition_valid(&PhaseId::Single(0), &PhaseId::Single(0)));
        assert!(is_transition_valid(&PhaseId::Single(0), &PhaseId::Single(1)));
        assert!(!is_transition_valid(&PhaseId::Single(0), &PhaseId::Single(2)));
        assert!(is_transition_valid(
            &PhaseId::Single(0),
            &PhaseId::Range(0, 2)
        ));
    }

    #[test]
    fn test_simple_type_check() {
        let mut checker = TypeChecker::new();

        // Test environment operations
        checker.env.insert_variable("x".into(), Type::I32, None);
        checker.env.insert_variable("y".into(), Type::Bool, Some(PhaseId::Single(0)));

        let (ty, phase) = checker.env.lookup_variable("x").unwrap();
        assert_eq!(ty, Type::I32);
        assert_eq!(phase, None);

        let (ty, phase) = checker.env.lookup_variable("y").unwrap();
        assert_eq!(ty, Type::Bool);
        assert_eq!(phase, Some(PhaseId::Single(0)));
    }

    #[test]
    fn test_ast_type_conversion() {
        let checker = TypeChecker::new();

        // Test primitive types
        use crate::compiler::lexer::token::Span;
        let span = Span::new(0, 0, 0);

        let named_type = TypeExpr::Named(crate::compiler::parser::ast::Ident::new("i32".into(), span.clone()));
        assert_eq!(checker.ast_type_to_type(&named_type), Type::I32);

        let ref_type = TypeExpr::Reference(Box::new(Node::new(
            TypeExpr::Named(crate::compiler::parser::ast::Ident::new("bool".into(), span.clone())),
            span.clone(),
        )));
        assert_eq!(
            checker.ast_type_to_type(&ref_type),
            Type::Reference(Box::new(Type::Bool))
        );
    }
}
