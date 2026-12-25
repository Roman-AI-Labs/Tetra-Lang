//! Static lint rules for Tetra source programs.
//!
//! Lints are advisory warnings by default; `Tetra lint --deny-warnings` turns
//! them into a failing exit code. Rules are intentionally conservative to avoid
//! false positives on valid code.

use crate::compiler::lexer::token::Span;
use crate::compiler::parser::ast::*;

#[derive(Debug, Clone, PartialEq)]
pub struct LintIssue {
    pub span: Span,
    pub code: &'static str,
    pub message: String,
}

impl LintIssue {
    fn new(span: &Span, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            span: span.clone(),
            code,
            message: message.into(),
        }
    }
}

pub fn lint_program(program: &Program) -> Vec<LintIssue> {
    let mut linter = Linter {
        issues: Vec::new(),
        scopes: Vec::new(),
        global_uses: Vec::new(),
    };
    for item in &program.items {
        linter.item(&item.node);
    }
    linter.issues
}

struct Binding {
    name: String,
    mutable: bool,
    used: bool,
    span: Span,
    is_param: bool,
}

struct Linter {
    issues: Vec<LintIssue>,
    scopes: Vec<Vec<Binding>>,
    /// Identifier uses collected before declarations are walked in some cases
    /// (kept simple: declarations are inserted before body walking).
    global_uses: Vec<String>,
}

impl Linter {
    fn push_scope(&mut self) {
        self.scopes.push(Vec::new());
    }

    fn pop_scope(&mut self) {
        if let Some(scope) = self.scopes.pop() {
            for b in scope {
                if !b.used && !b.is_param && !b.name.starts_with('_') {
                    self.issues.push(LintIssue::new(
                        &b.span,
                        "unused-variable",
                        format!("variable `{}` is never used", b.name),
                    ));
                }
            }
        }
    }

    fn declare(&mut self, name: &str, mutable: bool, span: &Span, is_param: bool) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.push(Binding {
                name: name.to_string(),
                mutable,
                used: false,
                span: span.clone(),
                is_param,
            });
        }
    }

    fn find_binding_mut(&mut self, name: &str) -> Option<&mut Binding> {
        for scope in self.scopes.iter_mut().rev() {
            for b in scope.iter_mut().rev() {
                if b.name == name {
                    return Some(b);
                }
            }
        }
        None
    }

    fn use_var(&mut self, name: &str) {
        if let Some(b) = self.find_binding_mut(name) {
            b.used = true;
        }
    }

    fn item(&mut self, item: &Item) {
        match item {
            Item::Fn(f) => {
                self.push_scope();
                for p in &f.params {
                    self.declare(&p.node.name.name, p.node.mutable, &p.node.name.span, true);
                }
                self.block(&f.body.node);
                self.pop_scope();
            }
            Item::Transition(t) => {
                self.push_scope();
                for p in &t.params {
                    self.declare(&p.node.name.name, p.node.mutable, &p.node.name.span, true);
                }
                self.block(&t.body.node);
                self.pop_scope();
            }
            Item::Impl(i) => {
                for entry in &i.items {
                    match &entry.node {
                        ImplItem::Fn(f) => self.item(&Item::Fn(f.clone())),
                        ImplItem::Const(c) => self.expr(&c.value),
                    }
                }
            }
            Item::Const(c) => self.expr(&c.value),
            Item::Module(m) => {
                for sub in &m.items {
                    self.item(&sub.node);
                }
            }
            Item::Struct(_) | Item::Enum(_) | Item::Import(_) | Item::Use(_) => {}
        }
    }

    fn block(&mut self, block: &Block) {
        self.push_scope();
        let mut terminated = false;
        let mut reported_unreachable = false;
        for stmt in &block.stmts {
            if terminated && !reported_unreachable {
                self.issues.push(LintIssue::new(
                    &stmt.span,
                    "unreachable-code",
                    "unreachable statement after terminator",
                ));
                reported_unreachable = true;
            }
            self.stmt(&stmt.node);
            if matches!(
                stmt.node,
                Stmt::Return(_) | Stmt::Break | Stmt::Continue
            ) {
                terminated = true;
            }
        }
        self.pop_scope();
    }

    fn stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Expr(e) => self.expr(e),
            Stmt::Let(l) => {
                self.expr(&l.value);
                self.declare(&l.name.name, l.mutable, &l.name.span, false);
            }
            Stmt::Return(e) => {
                if let Some(e) = e {
                    self.expr(e);
                }
            }
            Stmt::Break | Stmt::Continue => {}
            Stmt::If(if_stmt) => {
                self.expr(&if_stmt.condition);
                self.block(&if_stmt.then_block);
                for (cond, block) in &if_stmt.elifs {
                    self.expr(cond);
                    self.block(block);
                }
                if let Some(block) = &if_stmt.else_block {
                    self.block(block);
                }
            }
            Stmt::Loop(block) => self.block(&block.node),
            Stmt::While(cond, block) => {
                self.expr(cond);
                self.block(&block.node);
            }
            Stmt::For(var, iter, block) => {
                self.expr(iter);
                self.push_scope();
                self.declare(&var.name, false, &var.span, false);
                self.block(&block.node);
                self.pop_scope();
            }
            Stmt::FoldPhase(f) => self.expr(&f.source),
            Stmt::UnfoldPhase(u) => self.expr(&u.folded_expr),
            Stmt::JumpPhase(j) => {
                if let Some(c) = &j.condition {
                    self.expr(c);
                }
            }
            Stmt::ContinuePhase(_) => {}
            Stmt::AssertPhase(a) => self.expr(&a.condition),
        }
    }

    fn expr(&mut self, expr: &Node<Expr>) {
        match &expr.node {
            Expr::Literal(_) | Expr::CurrentPhase | Expr::Path(_) => {}
            Expr::Ident(id) => self.use_var(&id.name),
            Expr::FieldAccess(obj, _) | Expr::TupleFieldAccess(obj, _) => self.expr(obj),
            Expr::Index(obj, idx) => {
                self.expr(obj);
                self.expr(idx);
            }
            Expr::Unary(_, inner) => self.expr(inner),
            Expr::Binary(BinOp::Assign, lhs, rhs) => {
                if let Expr::Ident(id) = &lhs.node {
                    self.use_var(&id.name);
                    let mutable = self
                        .find_binding_mut(&id.name)
                        .map(|b| b.mutable)
                        .unwrap_or(true);
                    if !mutable {
                        self.issues.push(LintIssue::new(
                            &lhs.span,
                            "immutable-assignment",
                            format!(
                                "cannot assign to immutable variable `{}`; declare it with `let mut`",
                                id.name
                            ),
                        ));
                    }
                } else {
                    self.expr(lhs);
                }
                self.expr(rhs);
            }
            Expr::Binary(_, left, right) => {
                self.expr(left);
                self.expr(right);
            }
            Expr::IfExpr(if_expr) => {
                self.expr(&if_expr.condition);
                self.expr(&if_expr.then_expr);
                self.expr(&if_expr.else_expr);
            }
            Expr::Match(m) => {
                self.expr(&m.expr);
                for arm in &m.arms {
                    if let Some(g) = &arm.guard {
                        self.expr(g);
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
            Expr::Closure(c) => {
                self.push_scope();
                for p in &c.params {
                    self.declare(&p.name, false, &p.span, true);
                }
                self.expr(&c.body);
                self.pop_scope();
            }
            Expr::StructLiteral(s) => {
                for (_, e) in &s.fields {
                    self.expr(e);
                }
            }
            Expr::EnumStructLiteral(s) => {
                for (_, e) in &s.fields {
                    self.expr(e);
                }
            }
            Expr::Call(call) => {
                if !matches!(&call.function.node, Expr::Ident(_)) {
                    self.expr(&call.function);
                }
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
            Expr::Superpose(s) => {
                for e in &s.expressions {
                    self.expr(e);
                }
            }
            Expr::SuperposeLabeled(s) => {
                for (_, e) in &s.branches {
                    self.expr(e);
                }
            }
            Expr::Fold(f) => self.expr(&f.data),
            Expr::Unfold(u) => self.expr(&u.folded_data),
            Expr::TransitionExpr(t) => self.expr(&t.expr),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compiler::parser::Parser;

    fn lint(source: &str) -> Vec<LintIssue> {
        let mut parser = Parser::new(source);
        let program = parser.parse_program().expect("parse failed");
        lint_program(&program)
    }

    #[test]
    fn clean_program_has_no_warnings() {
        let issues = lint("fn main_fn() { let x: u64 = 1; emit_u64(x); }");
        assert!(issues.is_empty(), "unexpected issues: {:?}", issues);
    }

    #[test]
    fn warns_on_unused_variable() {
        let issues = lint("fn main_fn() { let unused: u64 = 1; }");
        assert!(issues.iter().any(|i| i.code == "unused-variable"));
    }

    #[test]
    fn warns_on_assignment_to_immutable_variable() {
        let issues = lint("fn main_fn() { let x: u64 = 1; x = 2; emit_u64(x); }");
        assert!(issues.iter().any(|i| i.code == "immutable-assignment"));
    }

    #[test]
    fn warns_on_unreachable_code() {
        let issues = lint("fn main_fn() { return; emit_u64(1); }");
        assert!(issues.iter().any(|i| i.code == "unreachable-code"));
    }

    #[test]
    fn mutable_used_variable_is_clean() {
        let issues = lint(
            "fn main_fn() { let mut i = 0; while (i < 3) { i = i + 1; } emit_u64(i); }",
        );
        assert!(issues.is_empty(), "unexpected issues: {:?}", issues);
    }
}
