//! What the names in a `fn` stand for, settled before any backend sees it.
//!
//! - A `fn` reads the constants of the file that declares it, whoever calls it
//!   (BUG-169). The backends evaluate a body among the caller's names, so each
//!   constant becomes its value.
//! - Verilog declares one `reg` per name in a whole `function`, so a `let` of
//!   another shape than an earlier one of its name, in a branch of its own,
//!   takes a name of its own (BUG-174).

use std::collections::{HashMap, HashSet};

use super::{
    Expr, ExprKind, File, FnStmt, ForEachSource, FuncDecl, Ident, LocalLet, Pattern, TopItem, Type,
    UnOp,
};
use crate::bits::Bits;
use crate::checker::consteval::{self, ConstVal, Env};

/// A `let`'s width, sign and (of an array) length.
type Shape = (u32, bool, usize);

/// The names in scope at one point of a `fn` body.
#[derive(Clone, Default)]
struct Scope {
    /// Bindings hiding a constant: a loop variable or a `match` binding
    /// (`check` refuses a parameter or `let`).
    hidden: HashSet<String>,
    /// Names a `let` or parameter has bound.
    bound: HashSet<String>,
    /// Bound names that go by another one.
    renamed: HashMap<String, String>,
}

struct Lower<'a> {
    env: &'a Env,
    scope: Scope,
    /// Every shape each name is declared with anywhere in the `fn`.
    shapes: HashMap<String, Vec<Shape>>,
    /// Width and sign of each array parameter's elements.
    elements: HashMap<String, (u32, bool)>,
    changed: bool,
}

/// The files with every `fn`'s names settled, or `None` when none changes.
pub(super) fn lower_fns(files: &[File]) -> Option<Vec<File>> {
    let mut out: Option<Vec<File>> = None;
    for (fi, file) in files.iter().enumerate() {
        let env = file_consts(file);
        for (ii, item) in file.items.iter().enumerate() {
            let TopItem::Func(f) = item else { continue };
            let mut f = f.clone();
            let mut lower = Lower {
                env: &env,
                scope: Scope::default(),
                shapes: HashMap::new(),
                elements: HashMap::new(),
                changed: false,
            };
            lower.func(&mut f);
            if lower.changed {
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

impl Lower<'_> {
    fn hide(&mut self, name: &Ident) {
        self.scope.hidden.insert(name.name.clone());
        self.scope.renamed.remove(&name.name);
    }

    fn func(&mut self, f: &mut FuncDecl) {
        for p in &mut f.params {
            self.ty(&mut p.ty);
        }
        self.ty(&mut f.ret);
        for p in &f.params {
            let Type::Array { elem, .. } = &p.ty else {
                continue;
            };
            let shape = match elem.as_ref() {
                Type::Bit => Some((1, false)),
                Type::Bits(w) | Type::Signed(w) => consteval::eval(w, self.env).ok().map(|w| {
                    let signed = matches!(elem.as_ref(), Type::Signed(_));
                    (w.to_i128_saturating() as u32, signed)
                }),
                _ => None,
            };
            if let Some(shape) = shape {
                self.elements.insert(p.name.name.clone(), shape);
            }
        }
        self.scope
            .bound
            .extend(f.params.iter().map(|p| p.name.name.clone()));
        self.stmts(&mut f.stmts);
        self.expr(&mut f.tail);
    }

    /// The Verilog name of a declaration of `name`: its own if every earlier
    /// one has this shape, unless `fresh` asks for one nothing else writes.
    fn declare(&mut self, name: &str, shape: Shape, fresh: bool) {
        let seen = self.shapes.entry(name.to_string()).or_default();
        let found = seen.iter().position(|s| *s == shape).filter(|_| !fresh);
        let i = found.unwrap_or_else(|| {
            seen.push(shape);
            seen.len() - 1
        });
        if i > 0 {
            // A `$` cannot occur in a user name, so this one is free.
            let new = format!("{name}${i}");
            self.scope.renamed.insert(name.to_string(), new);
            self.changed = true;
        } else {
            self.scope.renamed.remove(name);
        }
    }

    fn binding(&mut self, local: &mut LocalLet) {
        self.expr(&mut local.value);
        let name = local.name.name.clone();
        // A re-binding of a name in scope keeps its `reg`: the checker holds it
        // to the same shape.
        if self.scope.bound.insert(name.clone())
            && let Some(width) = local.inferred_width.get()
        {
            let len = match &local.value.kind {
                ExprKind::ArrayLit(elems) => elems.len(),
                _ => 0,
            };
            let shape = (width, local.inferred_signed.get(), len);
            self.declare(&name, shape, false);
        }
        if let Some(new) = self.scope.renamed.get(&name) {
            local.name.name = new.clone();
        }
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
        let outer = self.scope.clone();
        if let Some(var) = var {
            self.hide(var);
        }
        self.stmts(stmts);
        self.scope = outer;
    }

    fn stmts(&mut self, stmts: &mut [FnStmt]) {
        for stmt in stmts {
            match stmt {
                FnStmt::Let(local) => self.binding(local),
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
                    let mut element = None;
                    match source {
                        ForEachSource::Range { lo, hi } => {
                            self.expr(lo);
                            self.expr(hi);
                        }
                        ForEachSource::Elements(array) => {
                            element = self.elements.get(&array.name).copied();
                            if let Some(new) = self.scope.renamed.get(&array.name) {
                                array.name = new.clone();
                            }
                        }
                    }
                    let outer = self.scope.clone();
                    self.hide(var);
                    if let Some((width, signed)) = element {
                        // Its `reg` must not be one an outer binding reads.
                        let fresh = outer.bound.contains(&var.name);
                        self.declare(&var.name, (width, signed, 0), fresh);
                        self.scope.bound.insert(var.name.clone());
                        if let Some(new) = self.scope.renamed.get(&var.name) {
                            var.name = new.clone();
                        }
                    }
                    self.stmts(body);
                    self.scope = outer;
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
                if let Some(new) = self.scope.renamed.get(n) {
                    *n = new.clone();
                } else if !self.scope.hidden.contains(n)
                    && !self.scope.bound.contains(n)
                    && let Some(v) = self.env.get(n)
                {
                    *e = literal(v, e);
                    self.changed = true;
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
                    let outer = self.scope.clone();
                    for p in &arm.patterns {
                        if let Pattern::Variant { bindings, .. } = p {
                            bindings.iter().for_each(|b| self.hide(b));
                        }
                    }
                    self.expr(&mut arm.value);
                    self.scope = outer;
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
