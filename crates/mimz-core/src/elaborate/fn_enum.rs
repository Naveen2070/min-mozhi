//! An enum value is plain bits to the simulator. Module code is rewritten that
//! way as it is flattened; this does the same for a `fn`, whose types and body
//! would otherwise reach the evaluator still naming the enum (BUG-172).

use crate::ast::{Expr, FnStmt, FuncDecl, Type};

use super::rewrite::Rw;
use super::{enum_total, int_expr};

pub(super) fn lower_enums_in_func(f: &FuncDecl, rw: &Rw<'_, '_>) -> FuncDecl {
    let mut f = f.clone();
    if rw.enums.is_empty() {
        return f;
    }
    for p in &mut f.params {
        bits(&mut p.ty, rw);
    }
    bits(&mut f.ret, rw);
    stmts(&mut f.stmts, rw);
    expr(&mut f.tail, rw);
    f
}

fn bits(ty: &mut Type, rw: &Rw<'_, '_>) {
    if let Type::Named(name) = ty
        && let Some(e) = rw.enums.get(&name.name.name)
    {
        let width = int_expr(i128::from(enum_total(e, rw.consts)), name.name.span);
        *ty = Type::Bits(Box::new(width));
    }
}

/// An expression the rewrite refuses is left for the evaluator to report.
fn expr(e: &mut Expr, rw: &Rw<'_, '_>) {
    if let Ok(new) = rw.expr(e) {
        *e = new;
    }
}

fn stmts(list: &mut [FnStmt], rw: &Rw<'_, '_>) {
    for stmt in list {
        match stmt {
            FnStmt::Let(local) => expr(&mut local.value, rw),
            FnStmt::If { cond, then, els } => {
                expr(cond, rw);
                stmts(then, rw);
                if let Some(els) = els {
                    stmts(els, rw);
                }
            }
            FnStmt::Return(e) => expr(e, rw),
            FnStmt::Loop { body, .. } | FnStmt::ForEach { body, .. } => stmts(body, rw),
            FnStmt::Error(_) => {}
        }
    }
}
