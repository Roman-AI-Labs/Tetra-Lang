//! Tetra IR verifier and reference interpreter.
//!
//! The interpreter is a deterministic reference implementation of Tetra IR
//! semantics used for differential testing against the Rust and LLVM backends.
//! It is intentionally simple (no threads, no HTTP runtime) and covers the core
//! language + phase/fold/superpose operations.

use std::collections::{HashMap, HashSet};

use super::*;
use crate::compiler::parser::ast::PhaseId;

// ============================================================================
// Verifier
// ============================================================================

#[derive(Debug, Clone, PartialEq)]
pub struct VerifyIssue {
    pub function: String,
    pub message: String,
}

/// Structurally verify a Tetra IR program.
pub fn verify_program(program: &IrProgram) -> Result<(), Vec<VerifyIssue>> {
    let mut issues = Vec::new();
    let mut function_names = HashSet::new();
    let mut struct_names = HashSet::new();
    let mut enum_names = HashSet::new();
    let mut constant_names = HashSet::new();

    for f in &program.functions {
        if !function_names.insert(f.name.clone()) {
            issues.push(VerifyIssue {
                function: f.name.clone(),
                message: format!("duplicate function `{}`", f.name),
            });
        }
    }
    for s in &program.structs {
        if !struct_names.insert(s.name.clone()) {
            issues.push(VerifyIssue {
                function: "<module>".to_string(),
                message: format!("duplicate struct `{}`", s.name),
            });
        }
        if let Some(p) = &s.phase {
            if let Err(reason) = p.validate() {
                issues.push(VerifyIssue {
                    function: "<module>".to_string(),
                    message: format!("invalid phase on struct `{}`: {}", s.name, reason),
                });
            }
        }
        for (_, ty) in &s.fields {
            verify_type(ty, &mut issues, &format!("struct `{}`", s.name));
        }
    }
    for e in &program.enums {
        if !enum_names.insert(e.name.clone()) {
            issues.push(VerifyIssue {
                function: "<module>".to_string(),
                message: format!("duplicate enum `{}`", e.name),
            });
        }
        for v in &e.variants {
            match v {
                IrEnumVariant::Tuple(_, tys) => {
                    for ty in tys {
                        verify_type(ty, &mut issues, &format!("enum `{}`", e.name));
                    }
                }
                IrEnumVariant::Struct(_, fields) => {
                    for (_, ty) in fields {
                        verify_type(ty, &mut issues, &format!("enum `{}`", e.name));
                    }
                }
                IrEnumVariant::Unit(_) => {}
            }
        }
    }
    for c in &program.constants {
        constant_names.insert(c.name.clone());
        if let Some(ty) = &c.ty {
            verify_type(ty, &mut issues, &format!("constant `{}`", c.name));
        }
    }
    for t in &program.transitions {
        if !function_names.contains(&t.name) {
            function_names.insert(t.name.clone());
        }
        if let Err(reason) = t.from_phase.validate() {
            issues.push(VerifyIssue {
                function: t.name.clone(),
                message: format!("invalid transition source phase: {}", reason),
            });
        }
        if let Err(reason) = t.to_phase.validate() {
            issues.push(VerifyIssue {
                function: t.name.clone(),
                message: format!("invalid transition target phase: {}", reason),
            });
        }
        for p in &t.params {
            verify_type(&p.ty, &mut issues, &t.name);
        }
        verify_type(&t.return_type, &mut issues, &t.name);
    }

    let globals: HashSet<String> = constant_names;
    for f in &program.functions {
        if f.name == "main_fn" && !f.params.is_empty() {
            issues.push(VerifyIssue {
                function: f.name.clone(),
                message: "main_fn must take no parameters".to_string(),
            });
        }
        for p in &f.params {
            verify_type(&p.ty, &mut issues, &f.name);
        }
        verify_type(&f.return_type, &mut issues, &f.name);
        let mut scope = globals.clone();
        for p in &f.params {
            if !scope.insert(p.name.clone()) {
                issues.push(VerifyIssue {
                    function: f.name.clone(),
                    message: format!("duplicate parameter `{}`", p.name),
                });
            }
        }
        verify_block(
            &f.body,
            &mut scope,
            0,
            &function_names,
            &mut issues,
            &f.name,
        );
    }
    for m in &program.methods {
        for p in &m.function.params {
            verify_type(&p.ty, &mut issues, &m.function.name);
        }
        verify_type(&m.function.return_type, &mut issues, &m.function.name);
        let mut scope = globals.clone();
        for p in &m.function.params {
            scope.insert(p.name.clone());
        }
        verify_block(
            &m.function.body,
            &mut scope,
            0,
            &function_names,
            &mut issues,
            &m.function.name,
        );
    }
    for t in &program.transitions {
        let mut scope = globals.clone();
        for p in &t.params {
            scope.insert(p.name.clone());
        }
        verify_block(&t.body, &mut scope, 0, &function_names, &mut issues, &t.name);
    }
    for c in &program.constants {
        verify_expr(
            &c.value,
            &globals,
            &function_names,
            &mut issues,
            "<module>",
        );
    }

    if issues.is_empty() {
        Ok(())
    } else {
        Err(issues)
    }
}

fn verify_type(ty: &IrType, issues: &mut Vec<VerifyIssue>, context: &str) {
    match ty {
        IrType::Phase { inner, phase } => {
            if let Err(reason) = phase.validate() {
                issues.push(VerifyIssue {
                    function: context.to_string(),
                    message: format!("invalid phase in type: {}", reason),
                });
            }
            verify_type(inner, issues, context);
        }
        IrType::Reference { inner, .. }
        | IrType::Array { inner, .. }
        | IrType::Slice(inner)
        | IrType::Folded(inner) => verify_type(inner, issues, context),
        IrType::Tuple(items) | IrType::Superposition(items) => {
            for item in items {
                verify_type(item, issues, context);
            }
        }
        IrType::Function { params, ret } => {
            for p in params {
                verify_type(p, issues, context);
            }
            verify_type(ret, issues, context);
        }
        IrType::Generic { args, .. } => {
            for a in args {
                verify_type(a, issues, context);
            }
        }
        IrType::PhaseMap { key, value } => {
            verify_type(key, issues, context);
            verify_type(value, issues, context);
        }
        IrType::Unit
        | IrType::Bool
        | IrType::Int { .. }
        | IrType::Float { .. }
        | IrType::Char
        | IrType::String
        | IrType::Named(_)
        | IrType::MultiVector => {}
    }
}

fn verify_phase(phase: &PhaseId, issues: &mut Vec<VerifyIssue>, function: &str, context: &str) {
    if let Err(reason) = phase.validate() {
        issues.push(VerifyIssue {
            function: function.to_string(),
            message: format!("invalid phase in {}: {}", context, reason),
        });
    }
}

fn verify_block(
    stmts: &[IrStmt],
    scope: &mut HashSet<String>,
    loop_depth: usize,
    functions: &HashSet<String>,
    issues: &mut Vec<VerifyIssue>,
    function: &str,
) {
    for stmt in stmts {
        verify_stmt(stmt, scope, loop_depth, functions, issues, function);
    }
}

fn verify_stmt(
    stmt: &IrStmt,
    scope: &mut HashSet<String>,
    loop_depth: usize,
    functions: &HashSet<String>,
    issues: &mut Vec<VerifyIssue>,
    function: &str,
) {
    match stmt {
        IrStmt::Let { name, value, ty, .. } => {
            if let Some(ty) = ty {
                verify_type(ty, issues, function);
            }
            verify_expr(value, scope, functions, issues, function);
            scope.insert(name.clone());
        }
        IrStmt::Assign { target, value } => {
            verify_expr(target, scope, functions, issues, function);
            verify_expr(value, scope, functions, issues, function);
            if let IrExpr::Variable(name) = target {
                if !scope.contains(name) {
                    issues.push(VerifyIssue {
                        function: function.to_string(),
                        message: format!("assignment to undefined variable `{}`", name),
                    });
                }
            }
        }
        IrStmt::Expr(e) => verify_expr(e, scope, functions, issues, function),
        IrStmt::Return(e) => {
            if let Some(e) = e {
                verify_expr(e, scope, functions, issues, function);
            }
        }
        IrStmt::Break | IrStmt::Continue => {
            if loop_depth == 0 {
                issues.push(VerifyIssue {
                    function: function.to_string(),
                    message: "break/continue outside loop".to_string(),
                });
            }
        }
        IrStmt::If {
            condition,
            then_branch,
            else_branch,
        } => {
            verify_expr(condition, scope, functions, issues, function);
            let mut then_scope = scope.clone();
            verify_block(
                then_branch,
                &mut then_scope,
                loop_depth,
                functions,
                issues,
                function,
            );
            let mut else_scope = scope.clone();
            verify_block(
                else_branch,
                &mut else_scope,
                loop_depth,
                functions,
                issues,
                function,
            );
        }
        IrStmt::While { condition, body } => {
            verify_expr(condition, scope, functions, issues, function);
            let mut body_scope = scope.clone();
            verify_block(
                body,
                &mut body_scope,
                loop_depth + 1,
                functions,
                issues,
                function,
            );
        }
        IrStmt::Loop(body) => {
            let mut body_scope = scope.clone();
            verify_block(
                body,
                &mut body_scope,
                loop_depth + 1,
                functions,
                issues,
                function,
            );
        }
        IrStmt::For { var, iter, body } => {
            verify_expr(iter, scope, functions, issues, function);
            let mut body_scope = scope.clone();
            body_scope.insert(var.clone());
            verify_block(
                body,
                &mut body_scope,
                loop_depth + 1,
                functions,
                issues,
                function,
            );
        }
        IrStmt::FoldPhase { source, target_phase } => {
            verify_phase(target_phase, issues, function, "fold statement");
            verify_expr(source, scope, functions, issues, function);
        }
        IrStmt::UnfoldPhase { folded, target } => {
            verify_expr(folded, scope, functions, issues, function);
            if let Some(name) = target {
                scope.insert(name.clone());
            }
        }
        IrStmt::JumpPhase {
            target_phase,
            condition,
        } => {
            verify_phase(target_phase, issues, function, "jump statement");
            if let Some(cond) = condition {
                verify_expr(cond, scope, functions, issues, function);
            }
        }
        IrStmt::ContinuePhase { target_phase } => {
            verify_phase(target_phase, issues, function, "continue statement");
            if loop_depth == 0 {
                issues.push(VerifyIssue {
                    function: function.to_string(),
                    message: "continue@Phase outside loop".to_string(),
                });
            }
        }
        IrStmt::AssertPhase {
            condition,
            expected_phase,
        } => {
            verify_phase(expected_phase, issues, function, "assert_phase");
            verify_expr(condition, scope, functions, issues, function);
        }
    }
}

fn verify_expr(
    expr: &IrExpr,
    scope: &HashSet<String>,
    functions: &HashSet<String>,
    issues: &mut Vec<VerifyIssue>,
    function: &str,
) {
    match expr {
        IrExpr::Literal(_) | IrExpr::CurrentPhase | IrExpr::Path(_) => {}
        IrExpr::Variable(name) => {
            if !scope.contains(name) {
                issues.push(VerifyIssue {
                    function: function.to_string(),
                    message: format!("undefined variable `{}`", name),
                });
            }
        }
        IrExpr::Unary { expr, .. } => verify_expr(expr, scope, functions, issues, function),
        IrExpr::Binary { left, right, .. } => {
            verify_expr(left, scope, functions, issues, function);
            verify_expr(right, scope, functions, issues, function);
        }
        IrExpr::Call { function: callee, args } => {
            if let IrExpr::Variable(name) = &**callee {
                if !is_builtin(name) && !functions.contains(name) && !scope.contains(name) {
                    issues.push(VerifyIssue {
                        function: function.to_string(),
                        message: format!("call to unknown function `{}`", name),
                    });
                }
            } else {
                verify_expr(callee, scope, functions, issues, function);
            }
            for arg in args {
                verify_expr(arg, scope, functions, issues, function);
            }
        }
        IrExpr::MethodCall {
            receiver, args, ..
        } => {
            verify_expr(receiver, scope, functions, issues, function);
            for arg in args {
                verify_expr(arg, scope, functions, issues, function);
            }
        }
        IrExpr::FieldAccess { object, .. }
        | IrExpr::TupleFieldAccess { object, .. } => {
            verify_expr(object, scope, functions, issues, function)
        }
        IrExpr::Index { object, index } => {
            verify_expr(object, scope, functions, issues, function);
            verify_expr(index, scope, functions, issues, function);
        }
        IrExpr::If {
            condition,
            then_expr,
            else_expr,
        } => {
            verify_expr(condition, scope, functions, issues, function);
            verify_expr(then_expr, scope, functions, issues, function);
            verify_expr(else_expr, scope, functions, issues, function);
        }
        IrExpr::Match { expr, arms } => {
            verify_expr(expr, scope, functions, issues, function);
            for arm in arms {
                let mut arm_scope = scope.clone();
                collect_pattern_bindings(&arm.pattern, &mut arm_scope);
                if let Some(g) = &arm.guard {
                    verify_expr(g, &arm_scope, functions, issues, function);
                }
                verify_expr(&arm.body, &arm_scope, functions, issues, function);
            }
        }
        IrExpr::Tuple(items) | IrExpr::Array(items) => {
            for item in items {
                verify_expr(item, scope, functions, issues, function);
            }
        }
        IrExpr::Block(stmts) => {
            let mut block_scope = scope.clone();
            verify_block(stmts, &mut block_scope, 0, functions, issues, function);
        }
        IrExpr::Closure { params, body, .. } => {
            let mut closure_scope = scope.clone();
            for p in params {
                closure_scope.insert(p.clone());
            }
            verify_expr(body, &closure_scope, functions, issues, function);
        }
        IrExpr::StructLiteral { fields, .. } | IrExpr::EnumStructLiteral { fields, .. } => {
            for (_, e) in fields {
                verify_expr(e, scope, functions, issues, function);
            }
        }
        IrExpr::Superpose { branches } => {
            for (phase, e) in branches {
                if let Some(p) = phase {
                    verify_phase(p, issues, function, "superpose branch");
                }
                verify_expr(e, scope, functions, issues, function);
            }
        }
        IrExpr::Fold {
            value,
            target_phase,
            key,
        } => {
            if let Some(p) = target_phase {
                verify_phase(p, issues, function, "fold expression");
            }
            verify_expr(value, scope, functions, issues, function);
            if let Some(k) = key {
                verify_expr(k, scope, functions, issues, function);
            }
        }
        IrExpr::Unfold { folded, key } => {
            verify_expr(folded, scope, functions, issues, function);
            if let Some(k) = key {
                verify_expr(k, scope, functions, issues, function);
            }
        }
        IrExpr::Transition { value, target_phase } => {
            verify_phase(target_phase, issues, function, "transition expression");
            verify_expr(value, scope, functions, issues, function);
        }
        IrExpr::PhaseTransition { target_phase, target } => {
            if let Some(p) = target_phase {
                verify_phase(p, issues, function, "phase_transition");
            }
            verify_expr(target, scope, functions, issues, function);
        }
        IrExpr::MemoryRead { address, .. } => {
            verify_expr(address, scope, functions, issues, function)
        }
        IrExpr::MemoryWrite {
            address, value, ..
        } => {
            verify_expr(address, scope, functions, issues, function);
            verify_expr(value, scope, functions, issues, function);
        }
    }
}

fn collect_pattern_bindings(pattern: &IrPattern, scope: &mut HashSet<String>) {
    match pattern {
        IrPattern::Ident(name) => {
            scope.insert(name.clone());
        }
        IrPattern::Wildcard | IrPattern::Literal(_) => {}
        IrPattern::Tuple(items) | IrPattern::Array(items) | IrPattern::Or(items) => {
            for p in items {
                collect_pattern_bindings(p, scope);
            }
        }
        IrPattern::Struct(_, fields) => {
            for (name, p) in fields {
                match p {
                    Some(p) => collect_pattern_bindings(p, scope),
                    None => {
                        scope.insert(name.clone());
                    }
                }
            }
        }
        IrPattern::EnumStructVariant { fields, .. } => {
            for (name, p) in fields {
                match p {
                    Some(p) => collect_pattern_bindings(p, scope),
                    None => {
                        scope.insert(name.clone());
                    }
                }
            }
        }
        IrPattern::EnumVariant { fields, .. } => {
            for p in fields {
                collect_pattern_bindings(p, scope);
            }
        }
    }
}

fn is_builtin(name: &str) -> bool {
    matches!(
        name,
        "emit_u64"
            | "emit_str"
            | "emit_line"
            | "emit_stderr"
            | "exit"
            | "args_count"
            | "args_get"
            | "now_ns"
            | "u64_to_f64"
            | "sqrt"
            | "abs_f64"
            | "sin"
            | "cos"
            | "min_u64"
            | "max_u64"
            | "str_len"
            | "str_eq"
            | "str_concat"
            | "read_file"
            | "write_file"
            | "file_exists"
            | "panic"
            | "assert"
            | "phase_get"
            | "phase_transition"
            | "phase_write"
            | "phase_read"
            | "phase_has"
            | "phase_clear"
            | "phase_reset"
            | "fold_scalar"
            | "unfold_scalar"
            | "folded_observe"
            | "fold_mv"
            | "unfold_mv"
            | "multivector"
            | "geo_product"
            | "mv_reverse"
            | "mv_mix_key"
            | "mv_project_scalar"
            | "mv_projection_scalar"
            | "mv_scalar"
            | "mv_g0"
            | "mv_grade0"
            | "sin_taylor"
            | "cos_taylor"
            | "sincos_taylor"
            | "http_listen"
            | "http_accept"
            | "http_method"
            | "http_path"
            | "http_req_phase"
            | "http_body_u64"
            | "http_respond"
            | "http_handle_next"
            | "http_fold_put"
            | "http_fold_has"
            | "http_fold_get"
            | "http_fold_phase"
    )
}

// ============================================================================
// Interpreter
// ============================================================================

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Unit,
    Bool(bool),
    Int(i64),
    Uint(u64),
    Float(f64),
    String(String),
    Char(char),
    Tuple(Vec<Value>),
    Array(Vec<Value>),
    Struct {
        name: String,
        fields: Vec<(String, Value)>,
    },
    Folded {
        value: Box<Value>,
        bound_phase: u64,
    },
    Enum {
        enum_name: String,
        variant: String,
        fields: Vec<Value>,
    },
    Closure {
        params: Vec<String>,
        body: Box<IrExpr>,
        captured: Vec<HashMap<String, Value>>,
    },
}

impl Value {
    fn as_i64(&self) -> Result<i64, EvalError> {
        match self {
            Value::Int(v) => Ok(*v),
            Value::Uint(v) => Ok(*v as i64),
            Value::Bool(b) => Ok(if *b { 1 } else { 0 }),
            _ => Err(EvalError::Error(format!("expected integer, got {:?}", self))),
        }
    }

    fn as_u64(&self) -> Result<u64, EvalError> {
        match self {
            Value::Uint(v) => Ok(*v),
            Value::Int(v) => Ok(*v as u64),
            Value::Bool(b) => Ok(if *b { 1 } else { 0 }),
            _ => Err(EvalError::Error(format!("expected integer, got {:?}", self))),
        }
    }

    fn as_f64(&self) -> Result<f64, EvalError> {
        match self {
            Value::Float(v) => Ok(*v),
            Value::Int(v) => Ok(*v as f64),
            Value::Uint(v) => Ok(*v as f64),
            _ => Err(EvalError::Error(format!("expected number, got {:?}", self))),
        }
    }

    fn truthy(&self) -> bool {
        match self {
            Value::Bool(b) => *b,
            Value::Int(v) => *v != 0,
            Value::Uint(v) => *v != 0,
            Value::Float(v) => *v != 0.0,
            _ => false,
        }
    }

    fn coerce_to_type(self, ty: &IrType) -> Value {
        match (ty, self) {
            (IrType::Int { signed: false, .. }, Value::Int(v)) => Value::Uint(v as u64),
            (IrType::Int { signed: true, .. }, Value::Uint(v)) => Value::Int(v as i64),
            (_, v) => v,
        }
    }
}

#[derive(Debug, Clone)]
pub enum EvalError {
    Exit(i32),
    Error(String),
}

impl EvalError {
    fn msg(message: impl Into<String>) -> Self {
        EvalError::Error(message.into())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct InterpreterResult {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i32,
}

enum Flow {
    Normal,
    Return(Value),
    Break,
    Continue,
}

/// Execute a verified IR program (or verify first if requested).
pub fn run_program(
    program: &IrProgram,
    args: &[String],
) -> Result<InterpreterResult, String> {
    if let Err(issues) = verify_program(program) {
        let text = issues
            .iter()
            .map(|i| format!("{}: {}", i.function, i.message))
            .collect::<Vec<_>>()
            .join("\n");
        return Err(format!("IR verification failed:\n{}", text));
    }
    let mut interp = Interpreter::new(program, args.to_vec());
    interp.initialize_constants()?;
    if interp.functions.contains_key("main_fn") {
        match interp.call_function("main_fn", Vec::new()) {
            Ok(_) => {}
            Err(EvalError::Exit(code)) => {
                interp.exit_code = code;
            }
            Err(EvalError::Error(e)) => return Err(e),
        }
    } else {
        return Err("program has no main_fn entry point".to_string());
    }
    Ok(InterpreterResult {
        stdout: interp.stdout,
        stderr: interp.stderr,
        exit_code: interp.exit_code,
    })
}

struct Interpreter {
    functions: HashMap<String, IrFunction>,
    methods: HashMap<(String, String), IrFunction>,
    structs: HashMap<String, IrStruct>,
    enums: HashMap<String, IrEnum>,
    constants: HashMap<String, IrConst>,
    scopes: Vec<HashMap<String, Value>>,
    loops: usize,
    phase: u64,
    phase_mem: HashMap<(u64, u64), u64>,
    args: Vec<String>,
    stdout: String,
    stderr: String,
    exit_code: i32,
    depth: usize,
}

impl Interpreter {
    fn new(program: &IrProgram, args: Vec<String>) -> Self {
        let mut functions = HashMap::new();
        for f in &program.functions {
            functions.insert(f.name.clone(), f.clone());
        }
        let mut methods = HashMap::new();
        for m in &program.methods {
            methods.insert((m.type_name.clone(), m.function.name.clone()), m.function.clone());
        }
        for t in &program.transitions {
            functions.insert(
                t.name.clone(),
                IrFunction {
                    name: t.name.clone(),
                    generic_params: Vec::new(),
                    params: t.params.clone(),
                    return_type: t.return_type.clone(),
                    requires: Vec::new(),
                    phase: Some(t.from_phase.clone()),
                    body: t.body.clone(),
                },
            );
        }
        let mut structs = HashMap::new();
        for s in &program.structs {
            structs.insert(s.name.clone(), s.clone());
        }
        let mut enums = HashMap::new();
        for e in &program.enums {
            enums.insert(e.name.clone(), e.clone());
        }
        let mut constants = HashMap::new();
        for c in &program.constants {
            constants.insert(c.name.clone(), c.clone());
        }
        Self {
            functions,
            methods,
            structs,
            enums,
            constants,
            scopes: Vec::new(),
            loops: 0,
            phase: 0,
            phase_mem: HashMap::new(),
            args,
            stdout: String::new(),
            stderr: String::new(),
            exit_code: 0,
            depth: 0,
        }
    }

    fn initialize_constants(&mut self) -> Result<(), String> {
        let consts: Vec<IrConst> = self.constants.values().cloned().collect();
        self.scopes.push(HashMap::new());
        for c in consts {
            let value = self
                .eval_expr(&c.value)
                .map_err(|e| format!("constant `{}`: {:?}", c.name, e))?;
            if let Some(scope) = self.scopes.last_mut() {
                scope.insert(c.name.clone(), value);
            }
        }
        Ok(())
    }

    fn lookup(&self, name: &str) -> Option<Value> {
        for scope in self.scopes.iter().rev() {
            if let Some(v) = scope.get(name) {
                return Some(v.clone());
            }
        }
        None
    }

    fn set_var(&mut self, name: &str, value: Value) -> Result<(), EvalError> {
        for scope in self.scopes.iter_mut().rev() {
            if scope.contains_key(name) {
                scope.insert(name.to_string(), value);
                return Ok(());
            }
        }
        Err(EvalError::msg(format!("undefined variable `{}`", name)))
    }

    fn call_function(&mut self, name: &str, args: Vec<Value>) -> Result<Value, EvalError> {
        if self.depth > 256 {
            return Err(EvalError::msg("recursion depth exceeded"));
        }
        let function = self
            .functions
            .get(name)
            .cloned()
            .ok_or_else(|| EvalError::msg(format!("unknown function `{}`", name)))?;
        if args.len() != function.params.len() {
            return Err(EvalError::msg(format!(
                "function `{}` expects {} args, got {}",
                name,
                function.params.len(),
                args.len()
            )));
        }
        let saved_scopes = std::mem::take(&mut self.scopes);
        let saved_loops = self.loops;
        self.loops = 0;
        self.depth += 1;
        let mut frame = HashMap::new();
        for (p, v) in function.params.iter().zip(args.into_iter()) {
            frame.insert(p.name.clone(), v.coerce_to_type(&p.ty));
        }
        self.scopes.push(frame);
        let flow = self.exec_block(&function.body);
        let result = match flow {
            Ok(Flow::Return(v)) => Ok(v),
            Ok(_) => Ok(Value::Unit),
            Err(e) => Err(e),
        };
        self.depth -= 1;
        self.loops = saved_loops;
        self.scopes = saved_scopes;
        result
    }

    fn exec_block(&mut self, stmts: &[IrStmt]) -> Result<Flow, EvalError> {
        self.scopes.push(HashMap::new());
        let mut result = Ok(Flow::Normal);
        for stmt in stmts {
            match self.exec_stmt(stmt) {
                Ok(Flow::Normal) => {}
                other => {
                    result = other;
                    break;
                }
            }
        }
        self.scopes.pop();
        result
    }

    fn exec_stmt(&mut self, stmt: &IrStmt) -> Result<Flow, EvalError> {
        match stmt {
            IrStmt::Let {
                name,
                ty,
                value,
                ..
            } => {
                let mut v = self.eval_expr(value)?;
                if let Some(t) = ty {
                    v = v.coerce_to_type(t);
                }
                if let Some(scope) = self.scopes.last_mut() {
                    scope.insert(name.clone(), v);
                }
                Ok(Flow::Normal)
            }
            IrStmt::Assign { target, value } => {
                let v = self.eval_expr(value)?;
                match target {
                    IrExpr::Variable(name) => {
                        self.set_var(name, v)?;
                    }
                    IrExpr::Index { object, index } => {
                        let idx = self.eval_expr(index)?.as_i64()?;
                        if idx < 0 {
                            return Err(EvalError::msg("negative array index"));
                        }
                        match &**object {
                            IrExpr::Variable(name) => {
                                let mut container = self
                                    .lookup(name)
                                    .ok_or_else(|| EvalError::msg("undefined variable"))?;
                                match &mut container {
                                    Value::Array(items) => {
                                        if (idx as usize) >= items.len() {
                                            return Err(EvalError::msg("array index out of bounds"));
                                        }
                                        items[idx as usize] = v;
                                        self.set_var(name, container)?;
                                    }
                                    _ => return Err(EvalError::msg("indexed assignment on non-array")),
                                }
                            }
                            _ => return Err(EvalError::msg("unsupported assignment target")),
                        }
                    }
                    _ => return Err(EvalError::msg("unsupported assignment target")),
                }
                Ok(Flow::Normal)
            }
            IrStmt::Expr(e) => {
                self.eval_expr(e)?;
                Ok(Flow::Normal)
            }
            IrStmt::Return(e) => {
                let v = match e {
                    Some(e) => self.eval_expr(e)?,
                    None => Value::Unit,
                };
                Ok(Flow::Return(v))
            }
            IrStmt::Break => Ok(Flow::Break),
            IrStmt::Continue => Ok(Flow::Continue),
            IrStmt::If {
                condition,
                then_branch,
                else_branch,
            } => {
                let cond = self.eval_expr(condition)?;
                if cond.truthy() {
                    self.exec_block(then_branch)
                } else {
                    self.exec_block(else_branch)
                }
            }
            IrStmt::While { condition, body } => {
                self.loops += 1;
                let mut flow = Flow::Normal;
                loop {
                    let cond = self.eval_expr(condition)?;
                    if !cond.truthy() {
                        break;
                    }
                    match self.exec_block(body)? {
                        Flow::Normal | Flow::Continue => {}
                        Flow::Break => break,
                        Flow::Return(v) => {
                            flow = Flow::Return(v);
                            break;
                        }
                    }
                }
                self.loops -= 1;
                Ok(flow)
            }
            IrStmt::Loop(body) => {
                self.loops += 1;
                let mut flow = Flow::Normal;
                loop {
                    match self.exec_block(body)? {
                        Flow::Normal | Flow::Continue => {}
                        Flow::Break => break,
                        Flow::Return(v) => {
                            flow = Flow::Return(v);
                            break;
                        }
                    }
                }
                self.loops -= 1;
                Ok(flow)
            }
            IrStmt::For { var, iter, body } => {
                let iterable = self.eval_expr(iter)?;
                let items = match iterable {
                    Value::Array(items) | Value::Tuple(items) => items,
                    other => {
                        return Err(EvalError::msg(format!(
                            "for loop requires array/tuple, got {:?}",
                            other
                        )))
                    }
                };
                self.loops += 1;
                let mut flow = Flow::Normal;
                for item in items {
                    let mut frame = HashMap::new();
                    frame.insert(var.clone(), item);
                    self.scopes.push(frame);
                    let result = self.exec_block(body);
                    self.scopes.pop();
                    match result? {
                        Flow::Normal | Flow::Continue => {}
                        Flow::Break => break,
                        Flow::Return(v) => {
                            flow = Flow::Return(v);
                            break;
                        }
                    }
                }
                self.loops -= 1;
                Ok(flow)
            }
            IrStmt::FoldPhase {
                source,
                target_phase: _,
            } => {
                let _ = self.eval_expr(source)?;
                Ok(Flow::Normal)
            }
            IrStmt::UnfoldPhase { folded, target } => {
                let v = self.eval_expr(folded)?;
                let unfolded = match v {
                    Value::Folded { value, bound_phase } => {
                        if bound_phase != self.phase {
                            return Err(EvalError::msg(format!(
                                "phase mismatch on unfold: value bound to phase {}, current phase {}",
                                bound_phase, self.phase
                            )));
                        }
                        *value
                    }
                    other => other,
                };
                if let Some(name) = target {
                    if let Some(scope) = self.scopes.last_mut() {
                        scope.insert(name.clone(), unfolded);
                    }
                }
                Ok(Flow::Normal)
            }
            IrStmt::JumpPhase {
                target_phase,
                condition,
            } => {
                let run = match condition {
                    Some(c) => self.eval_expr(c)?.truthy(),
                    None => true,
                };
                if run {
                    self.phase = phase_u64(target_phase);
                }
                Ok(Flow::Normal)
            }
            IrStmt::ContinuePhase { target_phase } => {
                let expected = phase_u64(target_phase);
                if self.phase != expected {
                    return Err(EvalError::msg(format!(
                        "phase assertion failed: expected {}, current {}",
                        expected, self.phase
                    )));
                }
                Ok(Flow::Normal)
            }
            IrStmt::AssertPhase {
                condition,
                expected_phase,
            } => {
                let cond = self.eval_expr(condition)?;
                if !cond.truthy() {
                    return Err(EvalError::msg("assert_phase condition failed"));
                }
                let expected = phase_u64(expected_phase);
                if self.phase != expected {
                    return Err(EvalError::msg(format!(
                        "phase assertion failed: expected {}, current {}",
                        expected, self.phase
                    )));
                }
                Ok(Flow::Normal)
            }
        }
    }

    fn eval_expr(&mut self, expr: &IrExpr) -> Result<Value, EvalError> {
        match expr {
            IrExpr::Literal(lit) => Ok(match lit {
                IrLiteral::Integer(v) => Value::Int(*v as i64),
                IrLiteral::Float(v) => Value::Float(*v),
                IrLiteral::String(s) => Value::String(s.clone()),
                IrLiteral::Char(c) => Value::Char(*c),
                IrLiteral::Bool(b) => Value::Bool(*b),
                IrLiteral::Unit => Value::Unit,
            }),
            IrExpr::Variable(name) => self
                .lookup(name)
                .ok_or_else(|| EvalError::msg(format!("undefined variable `{}`", name))),
            IrExpr::Path(path) => {
                if path.len() == 2 {
                    let enum_name = &path[0];
                    let variant = &path[1];
                    if let Some(def) = self.enums.get(enum_name) {
                        if let Some(v) = def.variants.iter().find(|v| match v {
                            IrEnumVariant::Unit(n) => n == variant,
                            IrEnumVariant::Tuple(n, _) => n == variant,
                            IrEnumVariant::Struct(n, _) => n == variant,
                        }) {
                            match v {
                                IrEnumVariant::Unit(_) => {
                                    return Ok(Value::Enum {
                                        enum_name: enum_name.clone(),
                                        variant: variant.clone(),
                                        fields: Vec::new(),
                                    })
                                }
                                _ => {
                                    return Err(EvalError::msg(format!(
                                        "enum variant `{}::{}` requires constructor arguments",
                                        enum_name, variant
                                    )))
                                }
                            }
                        }
                    }
                    Err(EvalError::msg(format!(
                        "undefined enum variant `{}::{}`",
                        enum_name, variant
                    )))
                } else {
                    Err(EvalError::msg(format!(
                        "unsupported path `{}`",
                        path.join("::")
                    )))
                }
            }
            IrExpr::Unary { op, expr } => {
                let v = self.eval_expr(expr)?;
                match op {
                    IrUnOp::Not => Ok(Value::Bool(!v.truthy())),
                    IrUnOp::Neg => match v {
                        Value::Int(i) => Ok(Value::Int(i.wrapping_neg())),
                        Value::Float(f) => Ok(Value::Float(-f)),
                        other => Err(EvalError::msg(format!("cannot negate {:?}", other))),
                    },
                }
            }
            IrExpr::Binary { op, left, right } => {
                if *op == IrBinOp::Assign {
                    let v = self.eval_expr(right)?;
                    match &**left {
                        IrExpr::Variable(name) => {
                            self.set_var(name, v.clone())?;
                            return Ok(v);
                        }
                        _ => return Err(EvalError::msg("unsupported assignment target")),
                    }
                }
                let l = self.eval_expr(left)?;
                let r = self.eval_expr(right)?;
                eval_binary(*op, l, r)
            }
            IrExpr::Call { function, args } => {
                if let IrExpr::Variable(name) = &**function {
                    if let Some(Value::Closure { params, body, captured }) = self.lookup(name) {
                        let mut values = Vec::new();
                        for a in args {
                            values.push(self.eval_expr(a)?);
                        }
                        if values.len() != params.len() {
                            return Err(EvalError::msg(format!(
                                "closure expects {} args, got {}",
                                params.len(),
                                values.len()
                            )));
                        }
                        let saved_scopes = std::mem::replace(&mut self.scopes, captured);
                        let mut frame = HashMap::new();
                        for (p, v) in params.iter().zip(values.into_iter()) {
                            frame.insert(p.clone(), v);
                        }
                        self.scopes.push(frame);
                        let result = self.eval_expr(&body);
                        self.scopes = saved_scopes;
                        return result;
                    }
                    let values = args
                        .iter()
                        .map(|a| self.eval_expr(a))
                        .collect::<Result<Vec<_>, _>>()?;
                    if is_builtin(name) {
                        return self.call_builtin(name, values);
                    }
                    return self.call_function(name, values);
                }
                if let IrExpr::Path(path) = &**function {
                    if path.len() == 2 {
                        let enum_name = path[0].clone();
                        let variant = path[1].clone();
                        let values = args
                            .iter()
                            .map(|a| self.eval_expr(a))
                            .collect::<Result<Vec<_>, _>>()?;
                        if let Some(def) = self.enums.get(&enum_name) {
                            let valid = def.variants.iter().any(|v| match v {
                                IrEnumVariant::Unit(n) => n == &variant,
                                IrEnumVariant::Tuple(n, _) => n == &variant,
                                IrEnumVariant::Struct(n, _) => n == &variant,
                            });
                            if !valid {
                                return Err(EvalError::msg(format!(
                                    "undefined enum variant `{}::{}`",
                                    enum_name, variant
                                )));
                            }
                            return Ok(Value::Enum {
                                enum_name,
                                variant,
                                fields: values,
                            });
                        }
                    }
                    return Err(EvalError::msg(format!(
                        "unsupported path call `{}`",
                        path.join("::")
                    )));
                }
                let callee = self.eval_expr(function)?;
                if let Value::Closure { params, body, captured } = callee {
                    let mut values = Vec::new();
                    for a in args {
                        values.push(self.eval_expr(a)?);
                    }
                    if values.len() != params.len() {
                        return Err(EvalError::msg(format!(
                            "closure expects {} args, got {}",
                            params.len(),
                            values.len()
                        )));
                    }
                    let saved_scopes = std::mem::replace(&mut self.scopes, captured);
                    let mut frame = HashMap::new();
                    for (p, v) in params.iter().zip(values.into_iter()) {
                        frame.insert(p.clone(), v);
                    }
                    self.scopes.push(frame);
                    let result = self.eval_expr(&body);
                    self.scopes = saved_scopes;
                    result
                } else {
                    Err(EvalError::msg("indirect calls are unsupported"))
                }
            }
            IrExpr::MethodCall {
                receiver,
                method,
                args,
            } => {
                let recv = self.eval_expr(receiver)?;
                if let Value::Struct { name, .. } = &recv {
                    if let Some(f) = self.methods.get(&(name.clone(), method.clone())).cloned() {
                        let mut values = vec![recv];
                        for a in args {
                            values.push(self.eval_expr(a)?);
                        }
                        let saved_scopes = std::mem::take(&mut self.scopes);
                        let saved_loops = self.loops;
                        self.loops = 0;
                        self.depth += 1;
                        let mut frame = HashMap::new();
                        for (p, v) in f.params.iter().zip(values.into_iter()) {
                            frame.insert(p.name.clone(), v.coerce_to_type(&p.ty));
                        }
                        self.scopes.push(frame);
                        let result = self.exec_block(&f.body);
                        self.depth -= 1;
                        self.loops = saved_loops;
                        self.scopes = saved_scopes;
                        return match result {
                            Ok(Flow::Return(v)) => Ok(v),
                            Ok(_) => Ok(Value::Unit),
                            Err(e) => Err(e),
                        };
                    }
                }
                match (method.as_str(), recv) {
                    ("len", Value::Array(items)) => Ok(Value::Int(items.len() as i64)),
                    ("len", Value::Tuple(items)) => Ok(Value::Int(items.len() as i64)),
                    ("len", Value::String(s)) => Ok(Value::Int(s.len() as i64)),
                    (m, v) => Err(EvalError::msg(format!(
                        "unsupported method `{}` on {:?}",
                        m, v
                    ))),
                }
            }
            IrExpr::FieldAccess { object, field } => {
                let obj = self.eval_expr(object)?;
                match obj {
                    Value::Struct { fields, .. } => fields
                        .iter()
                        .find(|(n, _)| n == field)
                        .map(|(_, v)| v.clone())
                        .ok_or_else(|| EvalError::msg(format!("unknown field `{}`", field))),
                    other => Err(EvalError::msg(format!(
                        "field access `{}` on {:?}",
                        field, other
                    ))),
                }
            }
            IrExpr::TupleFieldAccess { object, index } => {
                let obj = self.eval_expr(object)?;
                match obj {
                    Value::Tuple(items) => items
                        .get(*index)
                        .cloned()
                        .ok_or_else(|| EvalError::msg("tuple index out of bounds")),
                    other => Err(EvalError::msg(format!(
                        "tuple field access on {:?}",
                        other
                    ))),
                }
            }
            IrExpr::Index { object, index } => {
                let obj = self.eval_expr(object)?;
                let idx = self.eval_expr(index)?.as_i64()?;
                if idx < 0 {
                    return Err(EvalError::msg("negative index"));
                }
                match obj {
                    Value::Array(items) | Value::Tuple(items) => items
                        .get(idx as usize)
                        .cloned()
                        .ok_or_else(|| EvalError::msg("index out of bounds")),
                    Value::String(s) => s
                        .chars()
                        .nth(idx as usize)
                        .map(Value::Char)
                        .ok_or_else(|| EvalError::msg("string index out of bounds")),
                    other => Err(EvalError::msg(format!("cannot index {:?}", other))),
                }
            }
            IrExpr::If {
                condition,
                then_expr,
                else_expr,
            } => {
                let cond = self.eval_expr(condition)?;
                if cond.truthy() {
                    self.eval_expr(then_expr)
                } else {
                    self.eval_expr(else_expr)
                }
            }
            IrExpr::Match { expr, arms } => {
                let value = self.eval_expr(expr)?;
                for arm in arms {
                    if let Some(bindings) = match_pattern(&arm.pattern, &value, &self.enums) {
                        let mut frame = bindings;
                        let guard_ok = match &arm.guard {
                            Some(g) => {
                                self.scopes.push(std::mem::take(&mut frame));
                                let ok = self.eval_expr(g).map(|v| v.truthy());
                                frame = self.scopes.pop().unwrap_or_default();
                                ok?
                            }
                            None => true,
                        };
                        if guard_ok {
                            self.scopes.push(frame);
                            let result = self.eval_expr(&arm.body);
                            self.scopes.pop();
                            return result;
                        }
                    }
                }
                Err(EvalError::msg("non-exhaustive match"))
            }
            IrExpr::Tuple(items) => {
                let mut out = Vec::new();
                for item in items {
                    out.push(self.eval_expr(item)?);
                }
                Ok(Value::Tuple(out))
            }
            IrExpr::Array(items) => {
                let mut out = Vec::new();
                for item in items {
                    out.push(self.eval_expr(item)?);
                }
                Ok(Value::Array(out))
            }
            IrExpr::Block(stmts) => {
                self.scopes.push(HashMap::new());
                let mut last = Value::Unit;
                let mut flow = Flow::Normal;
                for stmt in stmts {
                    match stmt {
                        IrStmt::Expr(e) => match self.eval_expr(e) {
                            Ok(v) => last = v,
                            Err(e) => {
                                self.scopes.pop();
                                return Err(e);
                            }
                        },
                        other => match self.exec_stmt(other) {
                            Ok(Flow::Normal) => {}
                            Ok(f) => {
                                flow = f;
                                break;
                            }
                            Err(e) => {
                                self.scopes.pop();
                                return Err(e);
                            }
                        },
                    }
                }
                self.scopes.pop();
                match flow {
                    Flow::Normal => Ok(last),
                    Flow::Return(v) => Err(EvalError::msg(format!(
                        "return inside block expression is unsupported ({:?})",
                        v
                    ))),
                    Flow::Break | Flow::Continue => {
                        Err(EvalError::msg("break/continue inside block expression"))
                    }
                }
            }
            IrExpr::Closure { params, body, .. } => Ok(Value::Closure {
                params: params.clone(),
                body: body.clone(),
                captured: self.scopes.clone(),
            }),
            IrExpr::StructLiteral { name, fields } => {
                let mut out = Vec::new();
                for (n, e) in fields {
                    out.push((n.clone(), self.eval_expr(e)?));
                }
                if let Some(def) = self.structs.get(name) {
                    for (expected, _) in &def.fields {
                        if !out.iter().any(|(n, _)| n == expected) {
                            return Err(EvalError::msg(format!(
                                "missing field `{}` in struct `{}`",
                                expected, name
                            )));
                        }
                    }
                }
                Ok(Value::Struct {
                    name: name.clone(),
                    fields: out,
                })
            }
            IrExpr::EnumStructLiteral { enum_name, variant, fields } => {
                // Evaluate source-order expressions first (left-to-right), then
                // arrange payload values in the variant's declaration order.
                let mut provided: Vec<(String, Value)> = Vec::new();
                for (fname, fexpr) in fields {
                    if provided.iter().any(|(n, _)| n == fname) {
                        return Err(EvalError::msg(format!(
                            "duplicate field `{}` in `{}::{}`",
                            fname, enum_name, variant
                        )));
                    }
                    provided.push((fname.clone(), self.eval_expr(fexpr)?));
                }
                let def = self.enums.get(enum_name).ok_or_else(|| {
                    EvalError::msg(format!("unknown enum `{}`", enum_name))
                })?;
                let declared = def
                    .variants
                    .iter()
                    .find_map(|v| match v {
                        IrEnumVariant::Struct(n, fs) if n == variant => Some(fs),
                        _ => None,
                    })
                    .ok_or_else(|| {
                        EvalError::msg(format!(
                            "enum variant `{}::{}` is not a struct variant",
                            enum_name, variant
                        ))
                    })?;
                let mut values = Vec::new();
                for (fname, _) in declared {
                    let value = provided
                        .iter()
                        .find(|(n, _)| n == fname)
                        .map(|(_, v)| v.clone())
                        .ok_or_else(|| {
                            EvalError::msg(format!(
                                "missing field `{}` in `{}::{}`",
                                fname, enum_name, variant
                            ))
                        })?;
                    values.push(value);
                }
                for (fname, _) in &provided {
                    if !declared.iter().any(|(n, _)| n == fname) {
                        return Err(EvalError::msg(format!(
                            "unknown field `{}` in `{}::{}`",
                            fname, enum_name, variant
                        )));
                    }
                }
                Ok(Value::Enum {
                    enum_name: enum_name.clone(),
                    variant: variant.clone(),
                    fields: values,
                })
            }
            IrExpr::Superpose { branches } => {
                let mut sum: Option<Value> = None;
                let labeled = branches.iter().any(|(p, _)| p.is_some());
                let prev = self.phase;
                for (phase, branch) in branches {
                    if let Some(p) = phase {
                        self.phase = phase_u64(p);
                    }
                    let v = self.eval_expr(branch)?;
                    sum = Some(match sum {
                        Some(s) => add_values(s, v)?,
                        None => v,
                    });
                }
                if labeled {
                    self.phase = prev;
                }
                Ok(sum.unwrap_or(Value::Int(0)))
            }
            IrExpr::Fold {
                value,
                target_phase,
                key,
            } => {
                let v = self.eval_expr(value)?;
                if let Some(key) = key {
                    let k = self.eval_expr(key)?.as_u64()?;
                    let f = v.as_f64()?;
                    Ok(Value::Uint(fold_scalar_bits(f, k, self.phase)))
                } else {
                    let bound = target_phase
                        .as_ref()
                        .map(phase_u64)
                        .ok_or_else(|| EvalError::msg("fold requires target phase"))?;
                    Ok(Value::Folded {
                        value: Box::new(v),
                        bound_phase: bound,
                    })
                }
            }
            IrExpr::Unfold { folded, key } => {
                let v = self.eval_expr(folded)?;
                if let Some(key) = key {
                    let k = self.eval_expr(key)?.as_u64()?;
                    let f = v.as_u64()?;
                    Ok(Value::Float(unfold_scalar_bits(f, k, self.phase)))
                } else {
                    match v {
                        Value::Folded { value, bound_phase } => {
                            if bound_phase != self.phase {
                                return Err(EvalError::msg(format!(
                                    "phase mismatch on unfold: value bound to phase {}, current phase {}",
                                    bound_phase, self.phase
                                )));
                            }
                            Ok(*value)
                        }
                        other => Err(EvalError::msg(format!(
                            "cannot unfold non-folded value {:?}",
                            other
                        ))),
                    }
                }
            }
            IrExpr::Transition { value, target_phase } => {
                let prev = self.phase;
                self.phase = phase_u64(target_phase);
                let v = self.eval_expr(value);
                self.phase = prev;
                v
            }
            IrExpr::PhaseTransition { target_phase, target } => {
                let target_value = match target_phase {
                    Some(p) => phase_u64(p),
                    None => self.eval_expr(target)?.as_u64()?,
                };
                let prev = self.phase;
                self.phase = target_value;
                Ok(Value::Uint(prev))
            }
            IrExpr::CurrentPhase => Ok(Value::Uint(self.phase)),
            IrExpr::MemoryRead { space, address } => {
                if *space != MemorySpace::PhaseLocal {
                    return Err(EvalError::msg("interpreter supports only phase-local memory"));
                }
                let slot = self.eval_expr(address)?.as_u64()?;
                let val = self
                    .phase_mem
                    .get(&(self.phase, slot))
                    .copied()
                    .unwrap_or(0);
                Ok(Value::Uint(val))
            }
            IrExpr::MemoryWrite {
                space,
                address,
                value,
            } => {
                if *space != MemorySpace::PhaseLocal {
                    return Err(EvalError::msg("interpreter supports only phase-local memory"));
                }
                let slot = self.eval_expr(address)?.as_u64()?;
                let val = self.eval_expr(value)?.as_u64()?;
                self.phase_mem.insert((self.phase, slot), val);
                Ok(Value::Uint(self.phase))
            }
        }
    }

    fn call_builtin(&mut self, name: &str, args: Vec<Value>) -> Result<Value, EvalError> {
        match name {
            "emit_u64" => {
                let v = args
                    .first()
                    .ok_or_else(|| EvalError::msg("emit_u64 missing arg"))?
                    .as_u64()?;
                self.stdout.push_str(&format!("{}\n", v));
                Ok(Value::Unit)
            }
            "emit_str" => {
                let v = args
                    .first()
                    .ok_or_else(|| EvalError::msg("emit_str missing arg"))?;
                self.stdout.push_str(&value_to_string(v));
                Ok(Value::Unit)
            }
            "emit_line" => {
                let v = args
                    .first()
                    .ok_or_else(|| EvalError::msg("emit_line missing arg"))?;
                self.stdout.push_str(&value_to_string(v));
                self.stdout.push('\n');
                Ok(Value::Unit)
            }
            "emit_stderr" => {
                let v = args
                    .first()
                    .ok_or_else(|| EvalError::msg("emit_stderr missing arg"))?;
                self.stderr.push_str(&value_to_string(v));
                Ok(Value::Unit)
            }
            "exit" => {
                let code = args
                    .first()
                    .map(|v| v.as_i64())
                    .transpose()?
                    .unwrap_or(0) as i32;
                Err(EvalError::Exit(code))
            }
            "args_count" => Ok(Value::Uint(self.args.len() as u64)),
            "args_get" => {
                let i = args
                    .first()
                    .map(|v| v.as_u64())
                    .transpose()?
                    .unwrap_or(0) as usize;
                Ok(Value::String(self.args.get(i).cloned().unwrap_or_default()))
            }
            "now_ns" => Ok(Value::Uint(0)),
            "sqrt" | "abs_f64" | "sin" | "cos" => {
                let x = args
                    .first()
                    .ok_or_else(|| EvalError::msg("math builtin missing arg"))?
                    .as_f64()?;
                let v = match name {
                    "sqrt" => x.sqrt(),
                    "abs_f64" => x.abs(),
                    "sin" => x.sin(),
                    "cos" => x.cos(),
                    _ => unreachable!(),
                };
                Ok(Value::Float(v))
            }
            "min_u64" | "max_u64" => {
                let a = args.first().ok_or_else(|| EvalError::msg("missing arg"))?.as_u64()?;
                let b = args.get(1).ok_or_else(|| EvalError::msg("missing arg"))?.as_u64()?;
                Ok(Value::Uint(if name == "min_u64" { a.min(b) } else { a.max(b) }))
            }
            "str_len" => {
                let s = match args.first() {
                    Some(Value::String(s)) => s.len() as u64,
                    _ => return Err(EvalError::msg("str_len expects a string")),
                };
                Ok(Value::Uint(s))
            }
            "str_eq" => {
                let a = match args.first() {
                    Some(Value::String(s)) => s.clone(),
                    _ => return Err(EvalError::msg("str_eq expects strings")),
                };
                let b = match args.get(1) {
                    Some(Value::String(s)) => s.clone(),
                    _ => return Err(EvalError::msg("str_eq expects strings")),
                };
                Ok(Value::Bool(a == b))
            }
            "str_concat" => {
                let a = match args.first() {
                    Some(Value::String(s)) => s.clone(),
                    _ => return Err(EvalError::msg("str_concat expects strings")),
                };
                let b = match args.get(1) {
                    Some(Value::String(s)) => s.clone(),
                    _ => return Err(EvalError::msg("str_concat expects strings")),
                };
                Ok(Value::String(a + &b))
            }
            "read_file" => {
                let path = match args.first() {
                    Some(Value::String(s)) => s.clone(),
                    _ => return Err(EvalError::msg("read_file expects a string path")),
                };
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                Ok(Value::String(text))
            }
            "write_file" => {
                let path = match args.first() {
                    Some(Value::String(s)) => s.clone(),
                    _ => return Err(EvalError::msg("write_file expects a string path")),
                };
                let content = match args.get(1) {
                    Some(Value::String(s)) => s.clone(),
                    _ => return Err(EvalError::msg("write_file expects string content")),
                };
                let ok = std::fs::write(&path, content).is_ok();
                Ok(Value::Uint(if ok { 1 } else { 0 }))
            }
            "file_exists" => {
                let path = match args.first() {
                    Some(Value::String(s)) => s.clone(),
                    _ => return Err(EvalError::msg("file_exists expects a string path")),
                };
                Ok(Value::Bool(std::path::Path::new(&path).exists()))
            }
            "panic" => {
                let msg = args
                    .first()
                    .map(value_to_string)
                    .unwrap_or_else(|| "panic".to_string());
                Err(EvalError::msg(format!("panic: {}", msg)))
            }
            "assert" => {
                let ok = args.first().map(|v| v.truthy()).unwrap_or(false);
                if !ok {
                    return Err(EvalError::msg("assertion failed"));
                }
                Ok(Value::Unit)
            }
            "u64_to_f64" => {
                let v = args
                    .first()
                    .ok_or_else(|| EvalError::msg("u64_to_f64 missing arg"))?
                    .as_u64()?;
                Ok(Value::Float(v as f64))
            }
            "phase_get" => Ok(Value::Uint(self.phase)),
            "phase_transition" => {
                let to = args
                    .first()
                    .ok_or_else(|| EvalError::msg("phase_transition missing arg"))?
                    .as_u64()?;
                let prev = self.phase;
                self.phase = to;
                Ok(Value::Uint(prev))
            }
            "phase_write" => {
                let slot = args
                    .first()
                    .ok_or_else(|| EvalError::msg("phase_write missing slot"))?
                    .as_u64()?;
                let val = args
                    .get(1)
                    .ok_or_else(|| EvalError::msg("phase_write missing value"))?
                    .as_u64()?;
                self.phase_mem.insert((self.phase, slot), val);
                Ok(Value::Uint(self.phase))
            }
            "phase_read" => {
                let slot = args
                    .first()
                    .ok_or_else(|| EvalError::msg("phase_read missing slot"))?
                    .as_u64()?;
                let val = self
                    .phase_mem
                    .get(&(self.phase, slot))
                    .copied()
                    .unwrap_or(0);
                Ok(Value::Uint(val))
            }
            "phase_has" => {
                let slot = args
                    .first()
                    .ok_or_else(|| EvalError::msg("phase_has missing slot"))?
                    .as_u64()?;
                Ok(Value::Uint(
                    if self.phase_mem.contains_key(&(self.phase, slot)) {
                        1
                    } else {
                        0
                    },
                ))
            }
            "phase_clear" => {
                let slot = args
                    .first()
                    .ok_or_else(|| EvalError::msg("phase_clear missing slot"))?
                    .as_u64()?;
                Ok(Value::Uint(
                    if self.phase_mem.remove(&(self.phase, slot)).is_some() {
                        1
                    } else {
                        0
                    },
                ))
            }
            "phase_reset" => {
                let before = self.phase_mem.len();
                self.phase_mem.retain(|(p, _), _| *p != self.phase);
                Ok(Value::Uint((before - self.phase_mem.len()) as u64))
            }
            "fold_scalar" => {
                let v = args
                    .first()
                    .ok_or_else(|| EvalError::msg("fold_scalar missing value"))?
                    .as_f64()?;
                let k = args
                    .get(1)
                    .ok_or_else(|| EvalError::msg("fold_scalar missing key"))?
                    .as_u64()?;
                Ok(Value::Uint(fold_scalar_bits(v, k, self.phase)))
            }
            "unfold_scalar" => {
                let f = args
                    .first()
                    .ok_or_else(|| EvalError::msg("unfold_scalar missing folded"))?
                    .as_u64()?;
                let k = args
                    .get(1)
                    .ok_or_else(|| EvalError::msg("unfold_scalar missing key"))?
                    .as_u64()?;
                Ok(Value::Float(unfold_scalar_bits(f, k, self.phase)))
            }
            "folded_observe" => {
                let f = args
                    .first()
                    .ok_or_else(|| EvalError::msg("folded_observe missing arg"))?
                    .as_u64()?;
                let bits = (f & 0x000f_ffff_ffff_ffff) | 0x3ff0_0000_0000_0000;
                Ok(Value::Float(f64::from_bits(bits)))
            }
            other => Err(EvalError::msg(format!(
                "builtin `{}` is not supported by the reference interpreter",
                other
            ))),
        }
    }
}

fn value_to_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Int(i) => i.to_string(),
        Value::Uint(u) => u.to_string(),
        Value::Float(f) => f.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Char(c) => c.to_string(),
        Value::Unit => "()".to_string(),
        Value::Enum { enum_name, variant, fields } => {
            if fields.is_empty() {
                format!("{}::{}", enum_name, variant)
            } else {
                format!(
                    "{}::{}({})",
                    enum_name,
                    variant,
                    fields.iter().map(value_to_string).collect::<Vec<_>>().join(", ")
                )
            }
        }
        other => format!("{:?}", other),
    }
}

fn phase_u64(phase: &PhaseId) -> u64 {
    match phase {
        PhaseId::Single(n) => *n as u64,
        PhaseId::Range(start, _) => *start as u64,
    }
}

fn mix64(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^ (z >> 31)
}

fn fold_scalar_bits(value: f64, key: u64, phase: u64) -> u64 {
    let bits = value.to_bits();
    bits ^ mix64(key ^ mix64(phase))
}

fn unfold_scalar_bits(folded: u64, key: u64, phase: u64) -> f64 {
    let bits = folded ^ mix64(key ^ mix64(phase));
    f64::from_bits(bits)
}

fn add_values(a: Value, b: Value) -> Result<Value, EvalError> {
    match (a, b) {
        (Value::Int(x), Value::Int(y)) => Ok(Value::Int(x.wrapping_add(y))),
        (Value::Uint(x), Value::Uint(y)) => Ok(Value::Uint(x.wrapping_add(y))),
        (Value::Uint(x), Value::Int(y)) => Ok(Value::Uint(x.wrapping_add(y as u64))),
        (Value::Int(x), Value::Uint(y)) => Ok(Value::Uint((x as u64).wrapping_add(y))),
        (Value::Float(x), Value::Float(y)) => Ok(Value::Float(x + y)),
        (Value::Float(x), Value::Int(y)) => Ok(Value::Float(x + y as f64)),
        (Value::Float(x), Value::Uint(y)) => Ok(Value::Float(x + y as f64)),
        (Value::Int(x), Value::Float(y)) => Ok(Value::Float(x as f64 + y)),
        (Value::Uint(x), Value::Float(y)) => Ok(Value::Float(x as f64 + y)),
        (Value::String(x), Value::String(y)) => Ok(Value::String(x + &y)),
        (x, y) => Err(EvalError::msg(format!("cannot add {:?} and {:?}", x, y))),
    }
}

fn eval_binary(op: IrBinOp, l: Value, r: Value) -> Result<Value, EvalError> {
    use IrBinOp::*;
    match op {
        Assign => Err(EvalError::msg("assignment must target a variable")),
        And => Ok(Value::Bool(l.truthy() && r.truthy())),
        Or => Ok(Value::Bool(l.truthy() || r.truthy())),
        Eq | Ne | Lt | Le | Gt | Ge => {
            let result = match (&l, &r) {
                (Value::Int(a), Value::Int(b)) => match op {
                    Eq => a == b,
                    Ne => a != b,
                    Lt => a < b,
                    Le => a <= b,
                    Gt => a > b,
                    Ge => a >= b,
                    _ => unreachable!(),
                },
                (Value::Uint(a), Value::Uint(b)) => match op {
                    Eq => a == b,
                    Ne => a != b,
                    Lt => a < b,
                    Le => a <= b,
                    Gt => a > b,
                    Ge => a >= b,
                    _ => unreachable!(),
                },
                (Value::Uint(a), Value::Int(b)) => {
                    let a = *a;
                    let b = *b as u64;
                    match op {
                        Eq => a == b,
                        Ne => a != b,
                        Lt => a < b,
                        Le => a <= b,
                        Gt => a > b,
                        Ge => a >= b,
                        _ => unreachable!(),
                    }
                }
                (Value::Int(a), Value::Uint(b)) => {
                    let a = *a as u64;
                    let b = *b;
                    match op {
                        Eq => a == b,
                        Ne => a != b,
                        Lt => a < b,
                        Le => a <= b,
                        Gt => a > b,
                        Ge => a >= b,
                        _ => unreachable!(),
                    }
                }
                (Value::Float(_), _)
                | (_, Value::Float(_)) => {
                    let a = l.as_f64()?;
                    let b = r.as_f64()?;
                    match op {
                        Eq => a == b,
                        Ne => a != b,
                        Lt => a < b,
                        Le => a <= b,
                        Gt => a > b,
                        Ge => a >= b,
                        _ => unreachable!(),
                    }
                }
                (Value::Bool(a), Value::Bool(b)) => match op {
                    Eq => a == b,
                    Ne => a != b,
                    _ => return Err(EvalError::msg("ordering comparison on bool")),
                },
                (Value::String(a), Value::String(b)) => match op {
                    Eq => a == b,
                    Ne => a != b,
                    Lt => a < b,
                    Le => a <= b,
                    Gt => a > b,
                    Ge => a >= b,
                    _ => unreachable!(),
                },
                _ => return Err(EvalError::msg(format!("cannot compare {:?} and {:?}", l, r))),
            };
            Ok(Value::Bool(result))
        }
        Add => add_values(l, r),
        Sub | Mul | Div | Rem => {
            if matches!(l, Value::Float(_)) || matches!(r, Value::Float(_)) {
                let a = l.as_f64()?;
                let b = r.as_f64()?;
                let out = match op {
                    Sub => a - b,
                    Mul => a * b,
                    Div => a / b,
                    Rem => a % b,
                    _ => unreachable!(),
                };
                Ok(Value::Float(out))
            } else if matches!(l, Value::Uint(_)) || matches!(r, Value::Uint(_)) {
                let a = l.as_u64()?;
                let b = r.as_u64()?;
                let out = match op {
                    Sub => a.wrapping_sub(b),
                    Mul => a.wrapping_mul(b),
                    Div => {
                        if b == 0 {
                            return Err(EvalError::msg("division by zero"));
                        }
                        a / b
                    }
                    Rem => {
                        if b == 0 {
                            return Err(EvalError::msg("remainder by zero"));
                        }
                        a % b
                    }
                    _ => unreachable!(),
                };
                Ok(Value::Uint(out))
            } else {
                let a = l.as_i64()?;
                let b = r.as_i64()?;
                let out = match op {
                    Sub => a.wrapping_sub(b),
                    Mul => a.wrapping_mul(b),
                    Div => {
                        if b == 0 {
                            return Err(EvalError::msg("division by zero"));
                        }
                        a.wrapping_div(b)
                    }
                    Rem => {
                        if b == 0 {
                            return Err(EvalError::msg("remainder by zero"));
                        }
                        a.wrapping_rem(b)
                    }
                    _ => unreachable!(),
                };
                Ok(Value::Int(out))
            }
        }
    }
}

fn match_pattern(
    pattern: &IrPattern,
    value: &Value,
    enums: &HashMap<String, IrEnum>,
) -> Option<HashMap<String, Value>> {
    let mut bindings = HashMap::new();
    if match_pattern_into(pattern, value, &mut bindings, enums) {
        Some(bindings)
    } else {
        None
    }
}

fn match_pattern_into(
    pattern: &IrPattern,
    value: &Value,
    bindings: &mut HashMap<String, Value>,
    enums: &HashMap<String, IrEnum>,
) -> bool {
    match pattern {
        IrPattern::Wildcard => true,
        IrPattern::Ident(name) => {
            bindings.insert(name.clone(), value.clone());
            true
        }
        IrPattern::Literal(lit) => match (lit, value) {
            (IrLiteral::Integer(v), Value::Int(x)) => *v as i64 == *x,
            (IrLiteral::Integer(v), Value::Uint(x)) => *v == *x,
            (IrLiteral::Float(v), Value::Float(x)) => v == x,
            (IrLiteral::Float(v), Value::Int(x)) => *v == *x as f64,
            (IrLiteral::Float(v), Value::Uint(x)) => *v == *x as f64,
            (IrLiteral::String(v), Value::String(x)) => v == x,
            (IrLiteral::Char(v), Value::Char(x)) => v == x,
            (IrLiteral::Bool(v), Value::Bool(x)) => v == x,
            (IrLiteral::Unit, Value::Unit) => true,
            _ => false,
        },
        IrPattern::Tuple(patterns) => match value {
            Value::Tuple(items) if items.len() == patterns.len() => patterns
                .iter()
                .zip(items.iter())
                .all(|(p, v)| match_pattern_into(p, v, bindings, enums)),
            _ => false,
        },
        IrPattern::Array(patterns) => match value {
            Value::Array(items) if items.len() == patterns.len() => patterns
                .iter()
                .zip(items.iter())
                .all(|(p, v)| match_pattern_into(p, v, bindings, enums)),
            _ => false,
        },
        IrPattern::EnumVariant { enum_name, variant, fields } => match value {
            Value::Enum { enum_name: vname, variant: vvariant, fields: vfields }
                if vvariant == variant
                    && enum_name
                        .as_ref()
                        .map(|e| e == vname)
                        .unwrap_or(true) =>
            {
                if fields.len() != vfields.len() {
                    return false;
                }
                fields
                    .iter()
                    .zip(vfields.iter())
                    .all(|(p, v)| match_pattern_into(p, v, bindings, enums))
            }
            _ => false,
        },
        IrPattern::EnumStructVariant { enum_name, variant, fields } => match value {
            Value::Enum { enum_name: vname, variant: vvariant, fields: vfields }
                if vvariant == variant
                    && enum_name
                        .as_ref()
                        .map(|e| e == vname)
                        .unwrap_or(true) =>
            {
                let declared = enums
                    .get(vname)
                    .and_then(|def| {
                        def.variants.iter().find_map(|v| match v {
                            IrEnumVariant::Struct(n, fs) if n == variant => Some(fs),
                            _ => None,
                        })
                    });
                let declared = match declared {
                    Some(d) => d,
                    None => return false,
                };
                if declared.len() != vfields.len() {
                    return false;
                }
                fields.iter().all(|(fname, pat)| {
                    let idx = match declared.iter().position(|(n, _)| n == fname) {
                        Some(i) => i,
                        None => return false,
                    };
                    let v = &vfields[idx];
                    match pat {
                        Some(p) => match_pattern_into(p, v, bindings, enums),
                        None => {
                            bindings.insert(fname.clone(), v.clone());
                            true
                        }
                    }
                })
            }
            _ => false,
        },
        IrPattern::Struct(name, fields) => match value {
            Value::Struct { name: vname, fields: vfields } if vname == name => fields.iter().all(
                |(fname, pat)| match vfields.iter().find(|(n, _)| n == fname) {
                    Some((_, v)) => match pat {
                        Some(p) => match_pattern_into(p, v, bindings, enums),
                        None => {
                            bindings.insert(fname.clone(), v.clone());
                            true
                        }
                    },
                    None => false,
                },
            ),
            _ => false,
        },
        IrPattern::Or(patterns) => patterns
            .iter()
            .any(|p| match_pattern_into(p, value, bindings, enums)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compiler::parser::Parser;

    fn ir(source: &str) -> IrProgram {
        let mut parser = Parser::new(source);
        let program = parser.parse_program().expect("parse failed");
        lower_program(&program)
    }

    fn run(source: &str, args: &[&str]) -> InterpreterResult {
        let program = ir(source);
        let args = args.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        run_program(&program, &args).expect("interpreter failed")
    }

    #[test]
    fn verifier_accepts_valid_program() {
        let p = ir("fn main_fn() -> u64 { let x: u64 = 1; return x + 2; }");
        assert!(verify_program(&p).is_ok());
    }

    #[test]
    fn verifier_rejects_undefined_variable_and_unknown_call() {
        let p = ir("fn main_fn() { let x = y; z(); }");
        let issues = verify_program(&p).unwrap_err();
        let messages = issues
            .iter()
            .map(|i| i.message.as_str())
            .collect::<Vec<_>>();
        assert!(messages.iter().any(|m| m.contains("undefined variable `y`")));
        assert!(messages.iter().any(|m| m.contains("unknown function `z`")));
    }

    #[test]
    fn verifier_rejects_break_outside_loop() {
        let p = ir("fn main_fn() { break; }");
        assert!(verify_program(&p).is_err());
    }

    #[test]
    fn interprets_arithmetic_and_control_flow() {
        let r = run(
            r#"
            fn main_fn() {
                let mut i = 0;
                let mut sum: u64 = 0;
                while (i < 10) {
                    if (i % 2 == 0) { sum = sum + i; }
                    i = i + 1;
                }
                emit_u64(sum);
            }
            "#,
            &[],
        );
        assert_eq!(r.stdout, "20\n");
        assert_eq!(r.exit_code, 0);
    }

    #[test]
    fn interprets_phase_fold_superpose_and_args() {
        let r = run(
            r#"
            fn main_fn() {
                phase_transition(7);
                emit_u64(phase_get());
                phase_write(0, 84);
                emit_u64(phase_read(0));
                let folded = fold_scalar(84.0, 42);
                let restored = unfold_scalar(folded, 42);
                if (restored == 84.0) { emit_u64(84); }
                let s = superpose { Phase(0): 10, Phase(1): 20 };
                emit_u64(s);
                emit_u64(args_count());
                emit_line(args_get(0));
            }
            "#,
            &["hello"],
        );
        assert_eq!(r.stdout, "7\n84\n84\n30\n1\nhello\n");
    }

    #[test]
    fn interpreter_handles_generic_fold_and_phase_mismatch() {
        let r = run(
            r#"
            fn main_fn() {
                phase_transition(2);
                let f = fold(41, Phase(2));
                emit_u64(unfold(f) + 1);
            }
            "#,
            &[],
        );
        assert_eq!(r.stdout, "42\n");

        let bad = run_program(
            &ir(
                r#"
                fn main_fn() {
                    let f = fold(1, Phase(2));
                    phase_transition(3);
                    emit_u64(unfold(f));
                }
                "#,
            ),
            &[],
        );
        assert!(bad.is_err());
    }

    #[test]
    fn interpreter_matches_phasebridge_example() {
        let source = include_str!("../../../examples/phasebridge_4d.tetra");
        let p = ir(source);
        let r = run_program(&p, &[]).expect("phasebridge failed in interpreter");
        assert_eq!(r.exit_code, 0);
        assert_eq!(r.stdout.lines().count(), 16);
        assert!(r.stdout.contains("10000001"));
        assert!(r.stdout.contains("99999999"));
    }
}
