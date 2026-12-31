//! A `fn` reads the constants of the file that declares it, whoever calls it
//! (BUG-169). The backends evaluate a body among the caller's names, so each
//! constant becomes its value before they see it.

use std::collections::HashSet;

use super::{
    Expr, ExprKind, File, FnStmt, ForEachSource, FuncDecl, Ident, Pattern, TopItem, Type, UnOp,
};
use crate::bits::Bits;
use crate::checker::consteval::{self, ConstVal, Env};

/// The constants a body may still name, less the bindings hiding them: a loop
/// variable or a `match` binding (`check` refuses a parameter or `let`).
struct Consts<'a> {
    env: &'a Env,
    hidden: HashSet<String>,
    folded: bool,
}

/// The files with every `fn`'s constants replaced by their values, or `None`
/// when no `fn` names one.
pub(super) fn fold_fn_consts(files: &[File]) -> Option<Vec<File>> {
    let mut out: Option<Vec<File>> = None;
    for (fi, file) in files.iter().enumerate() {
        let env = file_consts(file);
        if env.is_empty() {
            continue;
        }
        for (ii, item) in file.items.iter().enumerate() {
            let TopItem::Func(f) = item else { continue };
            let mut f = f.clone();
            let mut consts = Consts {
                env: &env,
                hidden: HashSet::new(),
                folded: false,
            };
            consts.func(&mut f);
            if consts.folded {
                out.get_or_insert_with(|| files.to_vec())[fi].items[ii] = TopItem::Func(f);
            }
        }
    }
    out
}

/// A file's constants, each able to use the ones above it.
fn file_consts(file: &File) -> Env {
    let mut env = Env::new();
    for item in &file.items {
        if let TopItem::Const(c) = item
            && let Ok(v) = consteval::eval(&c.value, &env)
        {
            env.insert(c.name.name.clone(), v);
        }
    }
    env
}

/// `v` as the expression a user would write for it.
fn literal(v: &ConstVal, e: &Expr) -> Expr {
    let int = |value: Bits, raw: String| Expr {
        kind: ExprKind::Int { value, raw },
        span: e.span,
    };
    if !v.is_negative() {
        let raw = crate::bits::to_decimal_string(&v.bits);
        return int(v.bits.clone(), raw);
    }
    let size = v.to_i128_saturating().unsigned_abs();
    Expr {
        kind: ExprKind::Unary {
            op: UnOp::Neg,
            expr: Box::new(int(Bits::from(size), size.to_string())),
        },
        span: e.span,
    }
}

impl Consts<'_> {
    fn hide(&mut self, name: &Ident) {
        self.hidden.insert(name.name.clone());
    }

    fn func(&mut self, f: &mut FuncDecl) {
        for p in &mut f.params {
            self.ty(&mut p.ty);
        }
        self.ty(&mut f.ret);
        self.stmts(&mut f.stmts);
        self.expr(&mut f.tail);
    }

    fn ty(&mut self, ty: &mut Type) {
        match ty {
            Type::Bit | Type::Named(_) => {}
            Type::Bits(e) | Type::Signed(e) => self.expr(e),
            Type::Bundle { args, .. } => args.iter_mut().for_each(|a| self.expr(&mut a.value)),
            Type::Array { elem, len } => {
                self.ty(elem);
                self.expr(len);
            }
        }
    }

    /// A branch or loop body, whose bindings end with it.
    fn block(&mut self, stmts: &mut [FnStmt], var: Option<&Ident>) {
        let outer = self.hidden.clone();
        if let Some(var) = var {
            self.hide(var);
        }
        self.stmts(stmts);
        self.hidden = outer;
    }

    fn stmts(&mut self, stmts: &mut [FnStmt]) {
        for stmt in stmts {
            match stmt {
                FnStmt::Let(local) => self.expr(&mut local.value),
                FnStmt::If { cond, then, els } => {
                    self.expr(cond);
                    self.block(then, None);
                    if let Some(els) = els {
                        self.block(els, None);
                    }
                }
                FnStmt::Return(e) => self.expr(e),
                FnStmt::Loop {
                    var, lo, hi, body, ..
                } => {
                    self.expr(lo);
                    self.expr(hi);
                    self.block(body, Some(var));
                }
                FnStmt::ForEach {
                    var, source, body, ..
                } => {
                    if let ForEachSource::Range { lo, hi } = source {
                        self.expr(lo);
                        self.expr(hi);
                    }
                    self.block(body, Some(var));
                }
                FnStmt::Error(_) => {}
            }
        }
    }

    fn all(&mut self, exprs: &mut [Expr]) {
        exprs.iter_mut().for_each(|e| self.expr(e));
    }

    fn expr(&mut self, e: &mut Expr) {
        match &mut e.kind {
            ExprKind::Ident(n) => {
                if !self.hidden.contains(n)
                    && let Some(v) = self.env.get(n)
                {
                    *e = literal(v, e);
                    self.folded = true;
                }
            }
            ExprKind::Int { .. } | ExprKind::Bool(_) => {}
            ExprKind::Field { base, .. } | ExprKind::Unary { expr: base, .. } => self.expr(base),
            ExprKind::Binary { lhs, rhs, .. } => {
                self.expr(lhs);
                self.expr(rhs);
            }
            ExprKind::IfExpr { cond, then, els } => {
                self.expr(cond);
                self.expr(then);
                self.expr(els);
            }
            ExprKind::Match { scrutinee, arms } => {
                self.expr(scrutinee);
                for arm in arms {
                    let outer = self.hidden.clone();
                    for p in &arm.patterns {
                        if let Pattern::Variant { bindings, .. } = p {
                            bindings.iter().for_each(|b| self.hide(b));
                        }
                    }
                    self.expr(&mut arm.value);
                    self.hidden = outer;
                }
            }
            ExprKind::Concat(parts) | ExprKind::ArrayLit(parts) => self.all(parts),
            ExprKind::Replicate { count, parts } => {
                self.expr(count);
                self.all(parts);
            }
            ExprKind::Index { base, index } => {
                self.expr(base);
                self.expr(index);
            }
            ExprKind::Slice { base, hi, lo } => {
                self.expr(base);
                self.expr(hi);
                self.expr(lo);
            }
            ExprKind::Call { args, .. }
            | ExprKind::FnCall { args, .. }
            | ExprKind::EnumConstruct { args, .. } => self.all(args),
            ExprKind::BundleLit(inits) => inits.iter_mut().for_each(|i| self.expr(&mut i.value)),
        }
    }
}
