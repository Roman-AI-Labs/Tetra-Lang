//! Safe, behaviour-preserving optimisations over the Tetra IR.
//!
//! These passes are intentionally conservative:
//! - constant folding for integer/boolean arithmetic and comparisons
//! - removal of unreachable statements after `return`/`break`/`continue`
//! - removal of immediately repeated `jump@Phase(n)` to the same target
//!
//! No optimisation assumes phase state across arbitrary function calls.

use super::*;

/// Run all IR optimisation passes on a program.
pub fn optimize_program(program: &mut IrProgram) {
    for f in &mut program.functions {
        optimize_stmts(&mut f.body);
    }
    for t in &mut program.transitions {
        optimize_stmts(&mut t.body);
    }
    for c in &mut program.constants {
        c.value = fold_expr(std::mem::replace(
            &mut c.value,
            IrExpr::Literal(IrLiteral::Unit),
        ));
    }
}

fn optimize_stmts(stmts: &mut Vec<IrStmt>) {
    // Optimise nested expressions/statements first.
    for stmt in stmts.iter_mut() {
        optimize_stmt(stmt);
    }

    // Remove unreachable statements after a terminator.
    if let Some(pos) = stmts
        .iter()
        .position(|s| matches!(s, IrStmt::Return(_) | IrStmt::Break | IrStmt::Continue))
    {
        stmts.truncate(pos + 1);
    }

    // Remove an immediately repeated jump to the same phase.
    let mut i = 1;
    while i < stmts.len() {
        let redundant = match (&stmts[i - 1], &stmts[i]) {
            (
                IrStmt::JumpPhase {
                    target_phase: a,
                    condition: None,
                },
                IrStmt::JumpPhase {
                    target_phase: b,
                    condition: None,
                },
            ) => a == b,
            _ => false,
        };
        if redundant {
            stmts.remove(i);
        } else {
            i += 1;
        }
    }
}

fn optimize_stmt(stmt: &mut IrStmt) {
    match stmt {
        IrStmt::Let { value, .. } => {
            *value = fold_expr(std::mem::replace(value, IrExpr::Literal(IrLiteral::Unit)));
        }
        IrStmt::Assign { target, value } => {
            *target = fold_expr(std::mem::replace(target, IrExpr::Literal(IrLiteral::Unit)));
            *value = fold_expr(std::mem::replace(value, IrExpr::Literal(IrLiteral::Unit)));
        }
        IrStmt::Expr(e) => {
            *e = fold_expr(std::mem::replace(e, IrExpr::Literal(IrLiteral::Unit)));
        }
        IrStmt::Return(e) => {
            if let Some(inner) = e {
                *inner = fold_expr(std::mem::replace(inner, IrExpr::Literal(IrLiteral::Unit)));
            }
        }
        IrStmt::If {
            condition,
            then_branch,
            else_branch,
        } => {
            *condition = fold_expr(std::mem::replace(
                condition,
                IrExpr::Literal(IrLiteral::Unit),
            ));
            optimize_stmts(then_branch);
            optimize_stmts(else_branch);
        }
        IrStmt::While { condition, body } => {
            *condition = fold_expr(std::mem::replace(
                condition,
                IrExpr::Literal(IrLiteral::Unit),
            ));
            optimize_stmts(body);
        }
        IrStmt::Loop(body) => optimize_stmts(body),
        IrStmt::For { iter, body, .. } => {
            *iter = fold_expr(std::mem::replace(iter, IrExpr::Literal(IrLiteral::Unit)));
            optimize_stmts(body);
        }
        IrStmt::FoldPhase { source, .. } => {
            *source = fold_expr(std::mem::replace(
                source,
                IrExpr::Literal(IrLiteral::Unit),
            ));
        }
        IrStmt::UnfoldPhase { folded, .. } => {
            *folded = fold_expr(std::mem::replace(
                folded,
                IrExpr::Literal(IrLiteral::Unit),
            ));
        }
        IrStmt::JumpPhase { condition, .. } => {
            if let Some(cond) = condition {
                *cond = fold_expr(std::mem::replace(cond, IrExpr::Literal(IrLiteral::Unit)));
            }
        }
        IrStmt::AssertPhase { condition, .. } => {
            *condition = fold_expr(std::mem::replace(
                condition,
                IrExpr::Literal(IrLiteral::Unit),
            ));
        }
        IrStmt::Break | IrStmt::Continue | IrStmt::ContinuePhase { .. } => {}
    }
}

fn fold_expr(expr: IrExpr) -> IrExpr {
    match expr {
        IrExpr::Unary { op, expr } => {
            let inner = fold_expr(*expr);
            match (op, &inner) {
                (IrUnOp::Neg, IrExpr::Literal(IrLiteral::Integer(v))) => {
                    IrExpr::Literal(IrLiteral::Integer((*v).wrapping_neg()))
                }
                (IrUnOp::Not, IrExpr::Literal(IrLiteral::Bool(b))) => {
                    IrExpr::Literal(IrLiteral::Bool(!b))
                }
                _ => IrExpr::Unary {
                    op,
                    expr: Box::new(inner),
                },
            }
        }
        IrExpr::Binary { op, left, right } => {
            let l = fold_expr(*left);
            let r = fold_expr(*right);
            if let (IrExpr::Literal(IrLiteral::Integer(a)), IrExpr::Literal(IrLiteral::Integer(b))) =
                (&l, &r)
            {
                let folded = match op {
                    IrBinOp::Add => Some(a.wrapping_add(*b)),
                    IrBinOp::Sub => Some(a.wrapping_sub(*b)),
                    IrBinOp::Mul => Some(a.wrapping_mul(*b)),
                    IrBinOp::Div if *b != 0 => Some(a / b),
                    IrBinOp::Rem if *b != 0 => Some(a % b),
                    _ => None,
                };
                if let Some(v) = folded {
                    return IrExpr::Literal(IrLiteral::Integer(v));
                }
                let cmp = match op {
                    IrBinOp::Eq => Some(a == b),
                    IrBinOp::Ne => Some(a != b),
                    IrBinOp::Lt => Some(a < b),
                    IrBinOp::Le => Some(a <= b),
                    IrBinOp::Gt => Some(a > b),
                    IrBinOp::Ge => Some(a >= b),
                    _ => None,
                };
                if let Some(v) = cmp {
                    return IrExpr::Literal(IrLiteral::Bool(v));
                }
            }
            if let (IrExpr::Literal(IrLiteral::Bool(a)), IrExpr::Literal(IrLiteral::Bool(b))) =
                (&l, &r)
            {
                match op {
                    IrBinOp::And => return IrExpr::Literal(IrLiteral::Bool(*a && *b)),
                    IrBinOp::Or => return IrExpr::Literal(IrLiteral::Bool(*a || *b)),
                    IrBinOp::Eq => return IrExpr::Literal(IrLiteral::Bool(a == b)),
                    IrBinOp::Ne => return IrExpr::Literal(IrLiteral::Bool(a != b)),
                    _ => {}
                }
            }
            IrExpr::Binary {
                op,
                left: Box::new(l),
                right: Box::new(r),
            }
        }
        IrExpr::Call { function, args } => IrExpr::Call {
            function: Box::new(fold_expr(*function)),
            args: args.into_iter().map(fold_expr).collect(),
        },
        IrExpr::MethodCall {
            receiver,
            method,
            args,
        } => IrExpr::MethodCall {
            receiver: Box::new(fold_expr(*receiver)),
            method,
            args: args.into_iter().map(fold_expr).collect(),
        },
        IrExpr::FieldAccess { object, field } => IrExpr::FieldAccess {
            object: Box::new(fold_expr(*object)),
            field,
        },
        IrExpr::TupleFieldAccess { object, index } => IrExpr::TupleFieldAccess {
            object: Box::new(fold_expr(*object)),
            index,
        },
        IrExpr::Index { object, index } => IrExpr::Index {
            object: Box::new(fold_expr(*object)),
            index: Box::new(fold_expr(*index)),
        },
        IrExpr::If {
            condition,
            then_expr,
            else_expr,
        } => IrExpr::If {
            condition: Box::new(fold_expr(*condition)),
            then_expr: Box::new(fold_expr(*then_expr)),
            else_expr: Box::new(fold_expr(*else_expr)),
        },
        IrExpr::Match { expr, arms } => IrExpr::Match {
            expr: Box::new(fold_expr(*expr)),
            arms: arms
                .into_iter()
                .map(|arm| IrMatchArm {
                    pattern: arm.pattern,
                    guard: arm.guard.map(fold_expr),
                    body: fold_expr(arm.body),
                })
                .collect(),
        },
        IrExpr::Tuple(items) => IrExpr::Tuple(items.into_iter().map(fold_expr).collect()),
        IrExpr::Array(items) => IrExpr::Array(items.into_iter().map(fold_expr).collect()),
        IrExpr::Block(mut stmts) => {
            optimize_stmts(&mut stmts);
            IrExpr::Block(stmts)
        }
        IrExpr::Closure { params, param_types, body } => IrExpr::Closure {
            params,
            param_types,
            body: Box::new(fold_expr(*body)),
        },
        IrExpr::StructLiteral { name, fields } => IrExpr::StructLiteral {
            name,
            fields: fields
                .into_iter()
                .map(|(n, e)| (n, fold_expr(e)))
                .collect(),
        },
        IrExpr::Superpose { branches } => IrExpr::Superpose {
            branches: branches
                .into_iter()
                .map(|(p, e)| (p, fold_expr(e)))
                .collect(),
        },
        IrExpr::Fold {
            value,
            target_phase,
            key,
        } => IrExpr::Fold {
            value: Box::new(fold_expr(*value)),
            target_phase,
            key: key.map(|k| Box::new(fold_expr(*k))),
        },
        IrExpr::Unfold { folded, key } => IrExpr::Unfold {
            folded: Box::new(fold_expr(*folded)),
            key: key.map(|k| Box::new(fold_expr(*k))),
        },
        IrExpr::Transition { value, target_phase } => IrExpr::Transition {
            value: Box::new(fold_expr(*value)),
            target_phase,
        },
        IrExpr::PhaseTransition { target_phase, target } => IrExpr::PhaseTransition {
            target_phase,
            target: Box::new(fold_expr(*target)),
        },
        IrExpr::MemoryRead { space, address } => IrExpr::MemoryRead {
            space,
            address: Box::new(fold_expr(*address)),
        },
        IrExpr::MemoryWrite {
            space,
            address,
            value,
        } => IrExpr::MemoryWrite {
            space,
            address: Box::new(fold_expr(*address)),
            value: Box::new(fold_expr(*value)),
        },
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compiler::parser::Parser;

    fn optimized(source: &str) -> IrProgram {
        let mut parser = Parser::new(source);
        let program = parser.parse_program().expect("parse failed");
        let mut ir = lower_program(&program);
        optimize_program(&mut ir);
        ir
    }

    #[test]
    fn folds_integer_constant_expressions() {
        let ir = optimized("fn main_fn() -> u64 { let x = 2 + 3 * 4; return x; }");
        assert!(matches!(
            &ir.functions[0].body[0],
            IrStmt::Let { value: IrExpr::Literal(IrLiteral::Integer(14)), .. }
        ));
    }

    #[test]
    fn removes_unreachable_statements_after_return() {
        let ir = optimized(
            "fn main_fn() -> u64 { return 1; let x = 2; return x; }",
        );
        assert_eq!(ir.functions[0].body.len(), 1);
        assert!(matches!(ir.functions[0].body[0], IrStmt::Return(_)));
    }

    #[test]
    fn removes_immediately_repeated_same_phase_jump() {
        let ir = optimized(
            "fn main_fn() { jump@Phase(2); jump@Phase(2); jump@Phase(3); }",
        );
        assert_eq!(ir.functions[0].body.len(), 2);
        assert!(matches!(
            ir.functions[0].body[0],
            IrStmt::JumpPhase { target_phase: PhaseId::Single(2), .. }
        ));
        assert!(matches!(
            ir.functions[0].body[1],
            IrStmt::JumpPhase { target_phase: PhaseId::Single(3), .. }
        ));
    }

    #[test]
    fn folds_boolean_comparisons() {
        let ir = optimized("fn main_fn() -> bool { return 3 < 4; }");
        match &ir.functions[0].body[0] {
            IrStmt::Return(Some(IrExpr::Literal(IrLiteral::Bool(true)))) => {}
            other => panic!("unexpected body: {:?}", other),
        }
    }
}
