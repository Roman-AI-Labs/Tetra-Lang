//! Phase-aware semantic validation pass.
//!
//! The existing `TypeChecker` performs type checking and some phase checks.
//! This pass adds span-aware validation of Tetra's phase constructs so the CLI
//! can report precise source locations. It intentionally enforces only rules
//! supported by documented semantics; where the language leaves behaviour
//! ambiguous (for example whether arbitrary phase jumps form an allowed graph,
//! or whether duplicate labels in `superpose` are errors), it does not invent
//! new restrictions.

use crate::compiler::lexer::token::Span;
use crate::compiler::parser::ast::*;

/// A span-aware semantic issue produced before code generation.
#[derive(Debug, Clone, PartialEq)]
pub struct SemanticIssue {
    pub span: Span,
    pub message: String,
    pub code: &'static str,
}

impl SemanticIssue {
    fn new(span: &Span, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            span: span.clone(),
            message: message.into(),
            code,
        }
    }
}

/// Validate phase annotations and phase operations across a parsed program.
pub fn analyze_program(program: &Program) -> Vec<SemanticIssue> {
    let mut analyzer = Analyzer { issues: Vec::new() };
    for item in &program.items {
        analyzer.item(&item.node, &item.span);
    }
    analyzer.issues
}

struct Analyzer {
    issues: Vec<SemanticIssue>,
}

impl Analyzer {
    fn validate_phase(&mut self, phase: &PhaseId, span: &Span, context: &str) {
        if let Err(reason) = phase.validate() {
            self.issues.push(SemanticIssue::new(
                span,
                "E_PHASE",
                format!("invalid phase in {}: {}", context, reason),
            ));
        }
    }

    fn item(&mut self, item: &Item, span: &Span) {
        match item {
            Item::Fn(f) => {
                for param in &f.params {
                    self.type_expr(&param.node.typ);
                }
                if let Some(ret) = &f.return_type {
                    self.type_expr(ret);
                }
                self.block(&f.body.node);
            }
            Item::Struct(s) => {
                if let Some(phase) = &s.phase {
                    self.validate_phase(phase, span, "struct phase annotation");
                }
                for field in &s.fields {
                    self.type_expr(&field.node.typ);
                }
            }
            Item::Enum(e) => {
                for variant in &e.variants {
                    match &variant.node {
                        EnumVariant::Tuple(_, types) => {
                            for ty in types {
                                self.type_expr(ty);
                            }
                        }
                        EnumVariant::Struct(_, fields) => {
                            for field in fields {
                                self.type_expr(&field.node.typ);
                            }
                        }
                        EnumVariant::Simple(_) => {}
                    }
                }
            }
            Item::Impl(i) => {
                for entry in &i.items {
                    match &entry.node {
                        ImplItem::Fn(f) => self.item(&Item::Fn(f.clone()), &entry.span),
                        ImplItem::Const(c) => {
                            self.expr(&c.value);
                            if let Some(ty) = &c.typ {
                                self.type_expr(ty);
                            }
                        }
                    }
                }
            }
            Item::Transition(t) => {
                self.validate_phase(&t.from_phase, span, "transition source phase");
                self.validate_phase(&t.to_phase, span, "transition target phase");
                for param in &t.params {
                    self.type_expr(&param.node.typ);
                }
                if let Some(ret) = &t.return_type {
                    self.type_expr(ret);
                }
                self.block(&t.body.node);
            }
            Item::Const(c) => {
                self.expr(&c.value);
                if let Some(ty) = &c.typ {
                    self.type_expr(ty);
                }
            }
            Item::Module(m) => {
                for sub in &m.items {
                    self.item(&sub.node, &sub.span);
                }
            }
            Item::Import(_) | Item::Use(_) => {}
        }
    }

    fn type_expr(&mut self, ty: &Node<TypeExpr>) {
        match &ty.node {
            TypeExpr::Generic(_, args) => {
                for arg in args {
                    self.type_expr(arg);
                }
            }
            TypeExpr::Reference(inner) | TypeExpr::MutReference(inner) => self.type_expr(inner),
            TypeExpr::Array(inner, _) | TypeExpr::Slice(inner) => self.type_expr(inner),
            TypeExpr::Tuple(items) | TypeExpr::Function(items, _) => {
                for item in items {
                    self.type_expr(item);
                }
            }
            TypeExpr::ConstrainedGeneric(inner, _) => self.type_expr(inner),
            TypeExpr::PhaseSpecific(inner, phase) => {
                self.type_expr(inner);
                self.validate_phase(phase, &ty.span, "phase-specific type");
            }
            TypeExpr::Superposition(items) => {
                for item in items {
                    self.type_expr(item);
                }
            }
            TypeExpr::Folded(inner) => self.type_expr(inner),
            TypeExpr::PhaseMap(k, v) => {
                self.type_expr(k);
                self.type_expr(v);
            }
            TypeExpr::PhaseBoundedLifetime(_, phase) => {
                self.validate_phase(phase, &ty.span, "phase-bounded lifetime");
            }
            TypeExpr::Named(_) | TypeExpr::MultiVector => {}
        }
    }

    fn block(&mut self, block: &Block) {
        self.block_with_loop_depth(block, 0);
    }

    fn block_with_loop_depth(&mut self, block: &Block, loop_depth: usize) {
        for stmt in &block.stmts {
            self.stmt(&stmt.node, &stmt.span, loop_depth);
        }
    }

    fn stmt(&mut self, stmt: &Stmt, span: &Span, loop_depth: usize) {
        match stmt {
            Stmt::Expr(e) => self.expr(e),
            Stmt::Let(l) => {
                if let Some(ty) = &l.typ {
                    self.type_expr(ty);
                }
                self.expr(&l.value);
            }
            Stmt::Return(e) => {
                if let Some(e) = e {
                    self.expr(e);
                }
            }
            Stmt::Break | Stmt::Continue => {}
            Stmt::If(if_stmt) => {
                self.expr(&if_stmt.condition);
                self.block_with_loop_depth(&if_stmt.then_block, loop_depth);
                for (cond, block) in &if_stmt.elifs {
                    self.expr(cond);
                    self.block_with_loop_depth(block, loop_depth);
                }
                if let Some(block) = &if_stmt.else_block {
                    self.block_with_loop_depth(block, loop_depth);
                }
            }
            Stmt::Loop(block) => self.block_with_loop_depth(&block.node, loop_depth + 1),
            Stmt::While(cond, block) => {
                self.expr(cond);
                self.block_with_loop_depth(&block.node, loop_depth + 1);
            }
            Stmt::For(_, iter, block) => {
                self.expr(iter);
                self.block_with_loop_depth(&block.node, loop_depth + 1);
            }
            Stmt::FoldPhase(fold) => {
                self.validate_phase(&fold.target_phase, span, "fold statement");
                self.expr(&fold.source);
            }
            Stmt::UnfoldPhase(unfold) => {
                self.expr(&unfold.folded_expr);
            }
            Stmt::JumpPhase(jump) => {
                self.validate_phase(&jump.target_phase, span, "jump statement");
                if let Some(cond) = &jump.condition {
                    self.expr(cond);
                }
            }
            Stmt::ContinuePhase(cont) => {
                self.validate_phase(&cont.target_phase, span, "continue statement");
                if loop_depth == 0 {
                    self.issues.push(SemanticIssue::new(
                        span,
                        "E_PHASE_CONTINUE",
                        "continue@Phase is only valid inside a loop",
                    ));
                }
            }
            Stmt::AssertPhase(assert) => {
                self.validate_phase(&assert.expected_phase, span, "assert_phase statement");
                self.expr(&assert.condition);
            }
        }
    }

    fn expr(&mut self, expr: &Node<Expr>) {
        match &expr.node {
            Expr::Literal(_) | Expr::Ident(_) | Expr::Path(_) | Expr::CurrentPhase => {}
            Expr::FieldAccess(inner, _) | Expr::TupleFieldAccess(inner, _) => self.expr(inner),
            Expr::Index(inner, index) => {
                self.expr(inner);
                self.expr(index);
            }
            Expr::Unary(_, inner) => self.expr(inner),
            Expr::Binary(_, left, right) => {
                self.expr(left);
                self.expr(right);
            }
            Expr::IfExpr(if_expr) => {
                self.expr(&if_expr.condition);
                self.expr(&if_expr.then_expr);
                self.expr(&if_expr.else_expr);
            }
            Expr::Match(match_expr) => {
                self.expr(&match_expr.expr);
                for arm in &match_expr.arms {
                    if let Some(guard) = &arm.guard {
                        self.expr(guard);
                    }
                    self.expr(&arm.body);
                }
            }
            Expr::Tuple(items) | Expr::Array(items) => {
                for item in items {
                    self.expr(item);
                }
            }
            Expr::Block(block) => self.block(&block.node),
            Expr::Closure(closure) => self.expr(&closure.body),
            Expr::StructLiteral(lit) => {
                for (_, value) in &lit.fields {
                    self.expr(value);
                }
            }
            Expr::EnumStructLiteral(lit) => {
                for (_, value) in &lit.fields {
                    self.expr(value);
                }
            }
            Expr::Call(call) => {
                self.expr(&call.function);
                for arg in &call.args {
                    self.expr(arg);
                }
            }
            Expr::MethodCall(obj, _, args) => {
                self.expr(obj);
                for arg in args {
                    self.expr(arg);
                }
            }
            Expr::Superpose(superpose) => {
                for branch in &superpose.expressions {
                    self.expr(branch);
                }
            }
            Expr::SuperposeLabeled(labeled) => {
                for (phase, branch) in &labeled.branches {
                    self.validate_phase(phase, &expr.span, "labeled superpose branch");
                    self.expr(branch);
                }
            }
            Expr::Fold(fold) => {
                self.validate_phase(&fold.target_phase, &expr.span, "fold expression");
                self.expr(&fold.data);
            }
            Expr::Unfold(unfold) => self.expr(&unfold.folded_data),
            Expr::TransitionExpr(transition) => {
                self.validate_phase(&transition.target_phase, &expr.span, "transition expression");
                self.expr(&transition.expr);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compiler::parser::Parser;

    fn issues(source: &str) -> Vec<SemanticIssue> {
        let mut parser = Parser::new(source);
        let program = parser.parse_program().expect("parse failed");
        analyze_program(&program)
    }

    #[test]
    fn valid_phase_program_has_no_issues() {
        let source = r#"
            fn main_fn() -> u64 {
                jump@Phase(2);
                let folded = fold_scalar(1.0, 7);
                let x = unfold_scalar(folded, 7);
                let s = superpose { Phase(0): x, Phase(1): x + 1 };
                return s;
            }
        "#;
        assert!(issues(source).is_empty(), "unexpected issues: {:?}", issues(source));
    }

    #[test]
    fn out_of_range_phase_is_reported_with_span() {
        let source = "fn main_fn() { jump@Phase(5000); }";
        let found = issues(source);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].code, "E_PHASE");
        assert_eq!(found[0].span.line, 1);
        assert!(found[0].message.contains("exceeds maximum"));
    }

    #[test]
    fn reversed_phase_range_is_reported() {
        let source = "fn main_fn() { let x = fold(1, Phase(5..2)); }";
        let found = issues(source);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].code, "E_PHASE");
        assert!(found[0].message.contains("less than end"));
    }

    #[test]
    fn continue_phase_outside_loop_is_reported() {
        let source = "fn main_fn() { continue@Phase(0); }";
        let found = issues(source);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].code, "E_PHASE_CONTINUE");
    }

    #[test]
    fn continue_phase_inside_loop_is_allowed() {
        let source = "fn main_fn() { loop { continue@Phase(0); } }";
        assert!(issues(source).is_empty());
    }
}
