//! What the names in a `fn` stand for, settled before any backend sees it.
//!
//! - A `fn` reads the constants of the file that declares it, whoever calls it
//!   (BUG-169). The backends evaluate a body among the caller's names, so each
//!   constant becomes its value.
//! - Verilog declares one `reg` per name in a whole `function`, so a `let` of
//!   another shape than an earlier one of its name, in a branch of its own,
//!   takes a name of its own (BUG-174).
//! - A `foreach` over an array becomes a loop with a `let` for the element, so
//!   no backend has to look the array up by name: a `let` may have given the
//!   name to another array (BUG-218, 221).

use std::cell::Cell;
use std::collections::{HashMap, HashSet};

use super::{
    Expr, ExprKind, File, FnStmt, ForEachSource, FuncDecl, Ident, LocalLet, Pattern, TopItem, Type,
    UnOp, rebound_below,
};
use crate::bits::Bits;
use crate::checker::consteval::{self, ConstVal, Env};
use crate::span::Span;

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
    /// Shape of each name declared in this block itself, not an outer one.
    here: HashMap<String, Shape>,
    /// `let`s of a constant, read as the constant expression itself.
    constant: HashMap<String, Expr>,
    /// Variables of the enclosing counted loops, constant in each iteration.
    counters: HashSet<String>,
}

struct Lower<'a> {
    env: &'a Env,
    scope: Scope,
    /// Every shape each name is declared with anywhere in the `fn`.
    shapes: HashMap<String, Vec<Shape>>,
    /// The shape of each `reg` that holds an array.
    arrays: HashMap<String, Shape>,
    changed: bool,
    /// Numbers the names `bind` hands out.
    fresh: u32,
    /// The next block is the whole body.
    top: bool,
}

/// The files with every `fn`'s names settled, or `None` when none changes.
pub(super) fn lower_fns(files: &[File]) -> Option<Vec<File>> {
    let mut out: Option<Vec<File>> = None;
    for (fi, file) in files.iter().enumerate() {
        let env = file_consts(file);
        for (ii, item) in file.items.iter().enumerate() {
            let mut lower = Lower {
                env: &env,
                scope: Scope::default(),
                shapes: HashMap::new(),
                arrays: HashMap::new(),
                changed: false,
                fresh: 0,
                top: true,
            };
            let mut item = item.clone();
            match &mut item {
                TopItem::Func(f) => lower.func(f),
                TopItem::Enum(e) => {
                    for f in e.variants.iter_mut().flat_map(|v| &mut v.fields) {
                        lower.ty(&mut f.ty);
                    }
                }
                TopItem::Bundle(b) => {
                    b.params.iter().for_each(|p| lower.hide(&p.name));
                    b.fields.iter_mut().for_each(|f| lower.ty(&mut f.ty));
                }
                _ => continue,
            }
            if lower.changed {
                out.get_or_insert_with(|| files.to_vec())[fi].items[ii] = item;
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
        self.scope.counters.remove(&name.name);
        self.scope.renamed.remove(&name.name);
        self.scope.constant.remove(&name.name);
    }

    /// Brings a loop, `foreach` or `match` variable into scope. One named like
    /// a variable that an inlined constant reads takes another name, or the
    /// constant would read this one instead.
    fn bind(&mut self, var: &mut Ident) {
        let captured = self.scope.constant.values().any(|e| reads(e, &var.name));
        self.hide(var);
        if captured {
            self.fresh += 1;
            let new = format!("{}$c{}", var.name, self.fresh);
            self.scope.renamed.insert(var.name.clone(), new.clone());
            var.name = new;
            self.changed = true;
        }
    }

    /// A width or length written over the file's constants.
    fn number(&self, e: &Expr) -> u32 {
        consteval::eval(e, self.env).map_or(0, |v| v.to_i128_saturating() as u32)
    }

    fn func(&mut self, f: &mut FuncDecl) {
        for p in &mut f.params {
            self.ty(&mut p.ty);
        }
        self.ty(&mut f.ret);
        for p in &f.params {
            // A parameter holds its own name's declaration, whatever its type.
            let shape = match &p.ty {
                Type::Bit => (1, false, 0),
                Type::Bits(w) | Type::Signed(w) => {
                    (self.number(w), matches!(p.ty, Type::Signed(_)), 0)
                }
                Type::Array { elem, len } => {
                    let width = match elem.as_ref() {
                        Type::Bits(w) | Type::Signed(w) => self.number(w),
                        _ => 1,
                    };
                    let signed = matches!(elem.as_ref(), Type::Signed(_));
                    let shape = (width, signed, self.number(len) as usize);
                    self.arrays.insert(p.name.name.clone(), shape);
                    shape
                }
                _ => (0, false, 0),
            };
            self.shapes.insert(p.name.name.clone(), vec![shape]);
            self.scope.here.insert(p.name.name.clone(), shape);
            self.scope.bound.insert(p.name.name.clone());
        }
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
        let name = local.name.name.clone();
        let new = self.scope.bound.insert(name.clone());
        if let Some(width) = local.inferred_width.get() {
            let len = match &local.value.kind {
                ExprKind::ArrayLit(elems) => elems.len(),
                _ => 0,
            };
            let shape = (width, local.inferred_signed.get(), len);
            // A re-binding in the same block may change shape, since the old
            // value is done with. One of an outer block's name keeps its
            // `reg`, and the checker holds it to the same shape.
            let reshaped = self.scope.here.get(&name).is_some_and(|s| *s != shape);
            if new || reshaped {
                let fresh = new && self.scope.hidden.contains(&name);
                if fresh {
                    // The unroller reads the loop variable by this name.
                    self.shapes
                        .entry(name.clone())
                        .or_insert_with(|| vec![(0, false, 0)]);
                }
                self.declare(&name, shape, fresh);
                self.scope.here.insert(name.clone(), shape);
            }
        }
        if let Some(new) = self.scope.renamed.get(&name) {
            local.name.name = new.clone();
        }
        if let (ExprKind::ArrayLit(elems), Some(width)) =
            (&local.value.kind, local.inferred_width.get())
        {
            let shape = (width, local.inferred_signed.get(), elems.len());
            self.arrays.insert(local.name.name.clone(), shape);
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
    fn block(&mut self, stmts: &mut Vec<FnStmt>, var: Option<&mut Ident>) {
        let outer = self.scope.clone();
        self.scope.here.clear();
        if let Some(var) = var {
            self.bind(var);
            self.scope.counters.insert(var.name.clone());
        }
        self.stmts(stmts);
        self.scope = outer;
    }

    /// The constant `local` may be read as: its value names nothing but loop
    /// variables, and nothing below this block writes the same `reg`.
    fn constant_let(&self, local: &LocalLet, rest: &[FnStmt], top: bool) -> Option<Expr> {
        let name = &local.name.name;
        if (!top && self.scope.bound.contains(name)) || rebound_below(rest, name) {
            return None;
        }
        if consteval::eval(&local.value, &Env::new()).is_ok() {
            return Some(local.value.clone());
        }
        self.counts(&local.value).then(|| local.value.clone())
    }

    /// Whether `e` is built only from numbers and loop variables.
    fn counts(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Int { .. } | ExprKind::Bool(_) => true,
            ExprKind::Ident(n) => self.scope.counters.contains(n),
            ExprKind::Unary { expr, .. } => self.counts(expr),
            ExprKind::Binary { lhs, rhs, .. } => self.counts(lhs) && self.counts(rhs),
            _ => false,
        }
    }

    /// A re-bound array's elements may read the array itself, which both
    /// backends write one element at a time (BUG-195). Each new value goes
    /// into a `let` of its own first: those are returned, and `stmt` is left
    /// reading them.
    fn saved_elements(&mut self, stmt: &mut FnStmt) -> Option<Vec<FnStmt>> {
        let FnStmt::Let(local) = stmt else {
            return None;
        };
        if !self.scope.bound.contains(&local.name.name) {
            return None;
        }
        let ExprKind::ArrayLit(elems) = &mut local.value.kind else {
            return None;
        };
        let prefix = format!("{}$t", local.name.name);
        // Already done, when the walk comes back to this statement.
        if elems
            .iter()
            .all(|e| matches!(&e.kind, ExprKind::Ident(n) if n.starts_with(&prefix)))
        {
            return None;
        }
        let mut temps = Vec::new();
        for (i, elem) in elems.iter_mut().enumerate() {
            let name = Ident {
                name: format!("{prefix}{i}"),
                span: elem.span,
            };
            let read = Expr {
                kind: ExprKind::Ident(name.name.clone()),
                span: elem.span,
            };
            temps.push(FnStmt::Let(LocalLet {
                name,
                value: std::mem::replace(elem, read),
                span: local.span,
                inferred_width: local.inferred_width.clone(),
                inferred_signed: local.inferred_signed.clone(),
            }));
        }
        Some(temps)
    }

    fn stmts(&mut self, stmts: &mut Vec<FnStmt>) {
        let top = std::mem::replace(&mut self.top, false);
        let mut i = 0;
        while i < stmts.len() {
            if let Some(temps) = self.saved_elements(&mut stmts[i]) {
                stmts.splice(i..i, temps);
                self.changed = true;
            }
            let (head, rest) = stmts.split_at_mut(i + 1);
            if let FnStmt::Let(local) = &mut head[i] {
                self.expr(&mut local.value);
                if let Some(value) = self.constant_let(local, rest, top) {
                    let name = local.name.name.clone();
                    self.scope.renamed.remove(&name);
                    self.scope.bound.remove(&name);
                    self.scope.constant.insert(name, value);
                    self.changed = true;
                    stmts.remove(i);
                    continue;
                }
                self.scope.constant.remove(&local.name.name);
            }
            i += 1;
            let stmt = &mut stmts[i - 1];
            let mut unrolled = None;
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
                    var,
                    source,
                    body,
                    span,
                } => {
                    let span = *span;
                    let mut element = None;
                    let counted = matches!(source, ForEachSource::Range { .. });
                    match source {
                        ForEachSource::Range { lo, hi } => {
                            self.expr(lo);
                            self.expr(hi);
                        }
                        ForEachSource::Elements(array) => {
                            if let Some(new) = self.scope.renamed.get(&array.name) {
                                array.name = new.clone();
                            }
                            let shape = self.arrays.get(&array.name);
                            element = shape.map(|&shape| (array.name.clone(), shape));
                        }
                    }
                    let outer = self.scope.clone();
                    self.scope.here.clear();
                    self.bind(var);
                    if counted {
                        self.scope.counters.insert(var.name.clone());
                    }
                    if let Some((_, (width, signed, _))) = element {
                        // Its `reg` must not be one an outer binding reads.
                        let loop_named = outer.hidden.contains(&var.name);
                        let fresh = outer.bound.contains(&var.name) || loop_named;
                        if loop_named {
                            // The unroller reads the loop variable by this name.
                            self.shapes
                                .entry(var.name.clone())
                                .or_insert_with(|| vec![(0, false, 0)]);
                        }
                        self.declare(&var.name, (width, signed, 0), fresh);
                        self.scope.bound.insert(var.name.clone());
                        if let Some(new) = self.scope.renamed.get(&var.name) {
                            var.name = new.clone();
                        }
                    }
                    self.stmts(body);
                    self.scope = outer;
                    if let Some((array, shape)) = element {
                        unrolled = Some(element_loop(var, &array, shape, body, span));
                        self.changed = true;
                    }
                }
                FnStmt::Error(_) => {}
            }
            if let Some(unrolled) = unrolled {
                *stmt = unrolled;
            }
        }
    }

    fn all(&mut self, exprs: &mut [Expr]) {
        exprs.iter_mut().for_each(|e| self.expr(e));
    }

    fn expr(&mut self, e: &mut Expr) {
        match &mut e.kind {
            ExprKind::Ident(n) => {
                if let Some(value) = self.scope.constant.get(n) {
                    *e = value.clone();
                    self.changed = true;
                } else if let Some(new) = self.scope.renamed.get(n) {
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
                    for p in &mut arm.patterns {
                        if let Pattern::Variant { bindings, .. } = p {
                            bindings.iter_mut().for_each(|b| self.bind(b));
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

/// Whether a constant expression reads `name`.
fn reads(e: &Expr, name: &str) -> bool {
    match &e.kind {
        ExprKind::Ident(n) => n == name,
        ExprKind::Unary { expr, .. } => reads(expr, name),
        ExprKind::Binary { lhs, rhs, .. } => reads(lhs, name) || reads(rhs, name),
        _ => false,
    }
}

/// `foreach var in array { body }` as a `loop` over the indices, `var` a `let`.
fn element_loop(
    var: &Ident,
    array: &str,
    (width, signed, len): Shape,
    body: &[FnStmt],
    span: Span,
) -> FnStmt {
    let index = Ident {
        // A `$` is in no user name, so no `let` can take this one.
        name: format!("__foreach_{}$idx", var.name),
        span,
    };
    let at = |kind| Expr { kind, span };
    let number = |n: usize| {
        at(ExprKind::Int {
            value: (n as u128).into(),
            raw: n.to_string(),
        })
    };
    let element = LocalLet {
        name: var.clone(),
        value: at(ExprKind::Index {
            base: Box::new(at(ExprKind::Ident(array.to_string()))),
            index: Box::new(at(ExprKind::Ident(index.name.clone()))),
        }),
        span,
        inferred_width: Cell::new(Some(width)),
        inferred_signed: Cell::new(signed),
    };
    let mut inner = vec![FnStmt::Let(element)];
    inner.extend_from_slice(body);
    FnStmt::Loop {
        var: index,
        lo: number(0),
        hi: number(len),
        body: inner,
        span,
    }
}
