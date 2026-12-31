//! A `fn` that takes or returns a bundle, rewritten so no backend needs to
//! know about it (BUG-10).
//!
//! Such a `fn` passes the bundle as one packed value, the first field in the
//! top bits: `fn f(p: B) -> B` becomes `fn f(p: bits[N]) -> bits[N]`. A `let`
//! stays a `let`, so re-binding in a loop or an `if` behaves as for any value.
//! Generated `fn`s pack the fields and read them back. Their names hold a `$`,
//! which no user name can.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};

use super::bundle_lower::{Signals, fields_of};
use super::{
    Arm, BinOp, Builtin, Expr, ExprKind, FieldInit, File, FnParam, FnStmt, FuncDecl, Ident,
    ModuleItem, Pattern, SeqStmt, TestDecl, TestStmt, TopItem, Type,
};
use crate::checker::consteval::{self, Env};
use crate::span::Span;

/// One field of a packed bundle.
#[derive(Clone, PartialEq, Eq)]
struct Field {
    name: String,
    width: u32,
    signed: bool,
    bit: bool,
}

type Layout = Vec<Field>;

/// The bundle-typed parts of one `fn`'s signature.
struct Sig {
    /// Per parameter: its layout, if it is a bundle.
    params: Vec<Option<Layout>>,
    /// The result's layout, if it is a bundle.
    ret: Option<Layout>,
}

/// What the names in the code being rewritten stand for.
#[derive(Clone)]
struct Scope<'a> {
    sigs: &'a HashMap<String, Sig>,
    /// The generated `fn`s, by name.
    helpers: &'a RefCell<BTreeMap<String, FuncDecl>>,
    /// Bundle-typed parameters and `let`s of a `fn`, each a packed value.
    packed: HashMap<String, Layout>,
    /// Bundle-typed signals of a module, which every backend reads by field.
    signals: HashSet<String>,
    /// Per instance of the module, its child's bundle-typed ports (BUG-170).
    ports: HashMap<String, HashSet<String>>,
}

/// The files with every bundle-typed `fn` rewritten, or `None` when there is
/// none.
pub fn lower_bundle_fns(files: &[File]) -> Option<Vec<File>> {
    let mut sigs = HashMap::new();
    for (fi, file) in files.iter().enumerate() {
        for item in &file.items {
            let TopItem::Func(f) = item else { continue };
            let params: Vec<_> = f
                .params
                .iter()
                .map(|p| layout_of(&p.ty, files, fi))
                .collect();
            let ret = layout_of(&f.ret, files, fi);
            if ret.is_some() || params.iter().any(Option::is_some) {
                sigs.insert(f.name.name.clone(), Sig { params, ret });
            }
        }
    }
    if sigs.is_empty() {
        return None;
    }
    let helpers = RefCell::new(BTreeMap::new());
    let mut out = files.to_vec();
    for (fi, file) in out.iter_mut().enumerate() {
        for item in &mut file.items {
            let mut scope = Scope {
                sigs: &sigs,
                helpers: &helpers,
                packed: HashMap::new(),
                signals: HashSet::new(),
                ports: HashMap::new(),
            };
            match item {
                TopItem::Func(f) => rewrite_fn(f, scope),
                TopItem::Module(m) => {
                    let mut signals = Signals::default();
                    signals.collect(&m.items, files, fi, false);
                    scope.signals = signals.bundles.into_keys().collect();
                    instance_ports(&m.items, files, &mut scope.ports);
                    rewrite_items(&mut m.items, &scope);
                }
                TopItem::Test(t) => rewrite_test(&mut t.body, &scope),
                _ => {}
            }
        }
    }
    let helpers = helpers.into_inner().into_values().map(TopItem::Func);
    out.first_mut()?.items.extend(helpers);
    Some(out)
}

/// Each instance's name, with its child module's bundle-typed ports.
fn instance_ports(
    items: &[ModuleItem],
    files: &[File],
    out: &mut HashMap<String, HashSet<String>>,
) {
    for item in items {
        match item {
            ModuleItem::Inst(inst) => {
                let child = files.iter().enumerate().find_map(|(fi, file)| {
                    file.items.iter().find_map(|i| {
                        let ports = match i {
                            TopItem::Module(m) if m.name.name == inst.module.name.name => &m.items,
                            _ => return None,
                        };
                        Some((fi, ports))
                    })
                });
                let Some((fi, ports)) = child else { continue };
                let bundles = ports.iter().filter_map(|p| match p {
                    ModuleItem::Port { name, ty, .. } => {
                        fields_of(ty, files, fi).map(|_| name.name.clone())
                    }
                    _ => None,
                });
                out.insert(inst.name.name.clone(), bundles.collect());
            }
            ModuleItem::Repeat(r) => instance_ports(&r.items, files, out),
            ModuleItem::ConstIf { then, els, .. } => {
                instance_ports(then, files, out);
                if let Some(els) = els {
                    instance_ports(els, files, out);
                }
            }
            _ => {}
        }
    }
}

/// `c.q`, a bundle output of instance `c` (or of `c[i]`): field `field` of it
/// is the child's split port `c.q_field`.
fn instance_field(e: &Expr, field: &str, scope: &Scope) -> Option<Expr> {
    let ExprKind::Field { base, field: port } = &e.kind else {
        return None;
    };
    let inst = match &base.kind {
        ExprKind::Ident(n) => n,
        ExprKind::Index { base, .. } => match &base.kind {
            ExprKind::Ident(n) => n,
            _ => return None,
        },
        _ => return None,
    };
    if !scope.ports.get(inst)?.contains(&port.name) {
        return None;
    }
    let mut base = base.clone();
    scalar(&mut base, scope);
    let field = Ident {
        name: format!("{}_{field}", port.name),
        span: port.span,
    };
    Some(expr(ExprKind::Field { base, field }, e.span))
}

/// Rewrites the expressions of a `test` block (BUG-167).
fn rewrite_test(stmts: &mut [TestStmt], scope: &Scope) {
    for stmt in stmts {
        match stmt {
            TestStmt::Drive { value, .. } => scalar(value, scope),
            TestStmt::Expect(e) => scalar(e, scope),
            TestStmt::If { cond, then, els } => {
                scalar(cond, scope);
                rewrite_test(then, scope);
                if let Some(els) = els {
                    rewrite_test(els, scope);
                }
            }
            TestStmt::Tick { .. } | TestStmt::Sim(_) | TestStmt::Error(_) => {}
        }
    }
}

/// The body of `test` with its bundle `fn` calls rewritten, when `lowered`
/// holds it (BUG-167).
pub fn lowered_test<'a>(lowered: Option<&'a [File]>, test: &'a TestDecl) -> &'a TestDecl {
    lowered
        .into_iter()
        .flatten()
        .flat_map(|f| &f.items)
        .find_map(|i| match i {
            TopItem::Test(t) if t.span == test.span && t.name == test.name => Some(t),
            _ => None,
        })
        .unwrap_or(test)
}

/// The layout of a bundle type whose field widths are all constants; `None`
/// for anything else, which the backends handle or refuse as before.
fn layout_of(ty: &Type, files: &[File], fi: usize) -> Option<Layout> {
    let env = file_consts(files, fi);
    fields_of(ty, files, fi)?
        .into_iter()
        .map(|(name, ty)| {
            let (width, signed, bit) = match &ty {
                Type::Bit => (1, false, true),
                Type::Bits(e) | Type::Signed(e) => {
                    let w = consteval::eval(e, &env).ok()?.to_i128_saturating();
                    (
                        u32::try_from(w).ok().filter(|w| *w > 0)?,
                        matches!(ty, Type::Signed(_)),
                        false,
                    )
                }
                _ => return None,
            };
            Some(Field {
                name: name.name,
                width,
                signed,
                bit,
            })
        })
        .collect()
}

/// Every file's constants, the ones of file `fi` winning.
fn file_consts(files: &[File], fi: usize) -> Env {
    let mut env = Env::new();
    let others = files.iter().enumerate().filter(|(i, _)| *i != fi);
    for (_, file) in others.chain(files.iter().enumerate().skip(fi).take(1)) {
        for item in &file.items {
            if let TopItem::Const(c) = item
                && let Ok(v) = consteval::eval(&c.value, &env)
            {
                env.insert(c.name.name.clone(), v);
            }
        }
    }
    env
}

fn total(layout: &Layout) -> u32 {
    layout.iter().map(|f| f.width).sum()
}

fn expr(kind: ExprKind, span: Span) -> Expr {
    Expr { kind, span }
}

fn ident(name: &str, span: Span) -> Expr {
    expr(ExprKind::Ident(name.to_string()), span)
}

fn int(v: u32, span: Span) -> Expr {
    let value = crate::bits::Bits::from(u128::from(v));
    expr(
        ExprKind::Int {
            raw: v.to_string(),
            value,
        },
        span,
    )
}

fn builtin(func: Builtin, arg: Expr, span: Span) -> Expr {
    let args = vec![arg];
    expr(ExprKind::Call { func, args }, span)
}

fn call(name: String, args: Vec<Expr>, span: Span) -> Expr {
    let name = Ident { name, span };
    expr(ExprKind::FnCall { name, args }, span)
}

fn bits_ty(width: u32, signed: bool, span: Span) -> Type {
    let w = Box::new(int(width, span));
    if signed {
        Type::Signed(w)
    } else {
        Type::Bits(w)
    }
}

fn field_ty(f: &Field, span: Span) -> Type {
    if f.bit {
        Type::Bit
    } else {
        bits_ty(f.width, f.signed, span)
    }
}

fn key(layout: &Layout) -> String {
    layout
        .iter()
        .map(|f| {
            let kind = match (f.bit, f.signed) {
                (true, _) => "b",
                (_, true) => "s",
                _ => "",
            };
            format!("${}${}{kind}", f.name, f.width)
        })
        .collect()
}

fn helper(scope: &Scope, name: &str, params: Vec<(String, Type)>, ret: Type, tail: Expr) {
    let span = tail.span;
    scope
        .helpers
        .borrow_mut()
        .entry(name.to_string())
        .or_insert_with(|| FuncDecl {
            name: Ident {
                name: name.to_string(),
                span,
            },
            params: params
                .into_iter()
                .map(|(name, ty)| FnParam {
                    name: Ident { name, span },
                    ty,
                    span,
                })
                .collect(),
            ret,
            stmts: Vec::new(),
            tail,
            span,
        });
}

/// The packed value made of `values`, one per field of `layout`.
fn pack(layout: &Layout, values: Vec<Expr>, scope: &Scope, span: Span) -> Expr {
    let name = format!("__mimz_pack{}", key(layout));
    // Named with a `$` too: a file `const` would fold over a field's own name,
    // and a field may be named like a Verilog keyword.
    let arg = |i: usize| format!("f${i}");
    let params = layout
        .iter()
        .enumerate()
        .map(|(i, f)| (arg(i), field_ty(f, span)))
        .collect();
    let parts: Vec<Expr> = layout
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let part = ident(&arg(i), span);
            if f.signed {
                builtin(Builtin::UnsignedCast, part, span)
            } else {
                part
            }
        })
        .collect();
    let tail = match <[Expr; 1]>::try_from(parts) {
        Ok([one]) => one,
        Err(parts) => expr(ExprKind::Concat(parts), span),
    };
    helper(
        scope,
        &name,
        params,
        bits_ty(total(layout), false, span),
        tail,
    );
    call(name, values, span)
}

/// Field `field` of the packed value `value`.
fn read(layout: &Layout, field: &str, value: Expr, scope: &Scope, span: Span) -> Option<Expr> {
    let i = layout.iter().position(|f| f.name == field)?;
    let f = &layout[i];
    let low: u32 = layout[i + 1..].iter().map(|f| f.width).sum();
    let name = format!("__mimz_get{}$${field}", key(layout));
    let whole = ident("x$", span);
    let part = if layout.len() == 1 {
        whole
    } else if f.bit {
        expr(
            ExprKind::Index {
                base: Box::new(whole),
                index: Box::new(int(low, span)),
            },
            span,
        )
    } else {
        expr(
            ExprKind::Slice {
                base: Box::new(whole),
                hi: Box::new(int(low + f.width - 1, span)),
                lo: Box::new(int(low, span)),
            },
            span,
        )
    };
    let tail = if f.signed {
        builtin(Builtin::SignedCast, part, span)
    } else {
        part
    };
    let params = vec![("x$".to_string(), bits_ty(total(layout), false, span))];
    helper(scope, &name, params, field_ty(f, span), tail);
    Some(call(name, vec![value], span))
}

/// Whether `e` is made of something only this rewrite knows how to read: a
/// literal, a bundle-returning call or a packed name.
fn needs_me(e: &Expr, scope: &Scope) -> bool {
    match &e.kind {
        ExprKind::BundleLit(_) => true,
        ExprKind::Ident(n) => scope.packed.contains_key(n),
        ExprKind::FnCall { name, .. } => {
            scope.sigs.get(&name.name).is_some_and(|s| s.ret.is_some())
        }
        ExprKind::IfExpr { then, els, .. } => needs_me(then, scope) || needs_me(els, scope),
        ExprKind::Match { arms, .. } => arms
            .iter()
            .any(|a| needs_me(&a.value, &arm_scope(&a.patterns, scope))),
        ExprKind::Binary {
            op: BinOp::Coalesce,
            lhs,
            rhs,
        } => needs_me(lhs, scope) || needs_me(rhs, scope),
        _ => false,
    }
}

fn is_bundle(e: &Expr, scope: &Scope) -> bool {
    match &e.kind {
        ExprKind::Ident(n) => scope.packed.contains_key(n) || scope.signals.contains(n),
        ExprKind::IfExpr { then, els, .. } => is_bundle(then, scope) || is_bundle(els, scope),
        ExprKind::Match { arms, .. } => arms
            .iter()
            .any(|a| is_bundle(&a.value, &arm_scope(&a.patterns, scope))),
        ExprKind::Binary {
            op: BinOp::Coalesce,
            lhs,
            rhs,
        } => is_bundle(lhs, scope) && is_bundle(rhs, scope),
        _ => needs_me(e, scope),
    }
}

/// `scope` without the names a `match` arm's patterns bind.
fn arm_scope<'a>(patterns: &[Pattern], scope: &Scope<'a>) -> Scope<'a> {
    let mut inner = scope.clone();
    for p in patterns {
        if let Pattern::Variant { bindings, .. } = p {
            for b in bindings {
                inner.packed.remove(&b.name);
                inner.signals.remove(&b.name);
            }
        }
    }
    inner
}

/// Field `field` of the bundle value `e`, as a plain value.
fn field_of(e: &Expr, field: &str, scope: &Scope) -> Expr {
    let span = e.span;
    let access = |base: Expr| {
        let field = Ident {
            name: field.to_string(),
            span,
        };
        let base = Box::new(base);
        expr(ExprKind::Field { base, field }, span)
    };
    let choose = |cond: Expr, then: Expr, els: Expr| {
        let (cond, then, els) = (Box::new(cond), Box::new(then), Box::new(els));
        expr(ExprKind::IfExpr { cond, then, els }, span)
    };
    let plain = |e: &Expr| {
        let mut e = e.clone();
        scalar(&mut e, scope);
        e
    };
    match &e.kind {
        ExprKind::Ident(n) => scope
            .packed
            .get(n)
            .and_then(|layout| read(layout, field, e.clone(), scope, span))
            .unwrap_or_else(|| access(e.clone())),
        ExprKind::FnCall { name, .. } => {
            let ret = scope.sigs.get(&name.name).and_then(|s| s.ret.as_ref());
            ret.and_then(|layout| read(layout, field, packed(e, layout, scope), scope, span))
                .unwrap_or_else(|| access(plain(e)))
        }
        ExprKind::BundleLit(inits) => inits
            .iter()
            .find(|i| i.name.name == field)
            .map(|i| plain(&i.value))
            .unwrap_or_else(|| access(e.clone())),
        ExprKind::IfExpr { cond, then, els } => choose(
            plain(cond),
            field_of(then, field, scope),
            field_of(els, field, scope),
        ),
        ExprKind::Match { scrutinee, arms } => {
            let arms = arms
                .iter()
                .map(|a| Arm {
                    patterns: a.patterns.clone(),
                    value: field_of(&a.value, field, &arm_scope(&a.patterns, scope)),
                })
                .collect();
            let scrutinee = Box::new(plain(scrutinee));
            expr(ExprKind::Match { scrutinee, arms }, span)
        }
        // `a ?? b` between bundles is `a` if it is valid, else `b`.
        ExprKind::Binary {
            op: BinOp::Coalesce,
            lhs,
            rhs,
        } => choose(
            field_of(lhs, "valid", scope),
            field_of(lhs, field, scope),
            field_of(rhs, field, scope),
        ),
        _ => instance_field(e, field, scope).unwrap_or_else(|| access(plain(e))),
    }
}

/// The bundle value `e`, packed as `want`.
fn packed(e: &Expr, want: &Layout, scope: &Scope) -> Expr {
    let span = e.span;
    let unpacked = || {
        let values = want.iter().map(|f| field_of(e, &f.name, scope)).collect();
        pack(want, values, scope, span)
    };
    match &e.kind {
        ExprKind::Ident(n) if scope.packed.get(n) == Some(want) => e.clone(),
        ExprKind::FnCall { name, args } => match scope.sigs.get(&name.name) {
            Some(sig) if sig.ret.as_ref() == Some(want) => {
                call(name.name.clone(), arguments(sig, args, scope), span)
            }
            _ => unpacked(),
        },
        ExprKind::IfExpr { cond, then, els } => {
            let mut cond = cond.clone();
            scalar(&mut cond, scope);
            let then = Box::new(packed(then, want, scope));
            let els = Box::new(packed(els, want, scope));
            expr(ExprKind::IfExpr { cond, then, els }, span)
        }
        ExprKind::Match { scrutinee, arms } => {
            let mut scrutinee = scrutinee.clone();
            scalar(&mut scrutinee, scope);
            let arms = arms
                .iter()
                .map(|a| Arm {
                    patterns: a.patterns.clone(),
                    value: packed(&a.value, want, &arm_scope(&a.patterns, scope)),
                })
                .collect();
            expr(ExprKind::Match { scrutinee, arms }, span)
        }
        _ => unpacked(),
    }
}

fn arguments(sig: &Sig, args: &[Expr], scope: &Scope) -> Vec<Expr> {
    args.iter()
        .zip(&sig.params)
        .map(|(arg, layout)| match layout {
            Some(layout) => packed(arg, layout, scope),
            None => {
                let mut arg = arg.clone();
                scalar(&mut arg, scope);
                arg
            }
        })
        .collect()
}

/// A bundle value where a bundle is wanted by field: a literal of its fields.
fn literal(layout: &Layout, e: &Expr, scope: &Scope) -> Expr {
    let inits = layout
        .iter()
        .map(|f| FieldInit {
            name: Ident {
                name: f.name.clone(),
                span: e.span,
            },
            value: field_of(e, &f.name, scope),
            span: e.span,
        })
        .collect();
    expr(ExprKind::BundleLit(inits), e.span)
}

/// Rewrites an expression in place.
fn scalar(e: &mut Expr, scope: &Scope) {
    let span = e.span;
    match &mut e.kind {
        ExprKind::Field { base, field } if needs_me(base, scope) => {
            *e = field_of(base, &field.name, scope);
        }
        ExprKind::FnCall { name, args } => match scope.sigs.get(&name.name) {
            Some(Sig { ret: Some(ret), .. }) => {
                let ret = ret.clone();
                *e = literal(&ret, e, scope);
            }
            Some(sig) => *args = arguments(sig, args, scope),
            None => args.iter_mut().for_each(|a| scalar(a, scope)),
        },
        ExprKind::Binary {
            op: BinOp::Coalesce,
            lhs,
            rhs,
        } if needs_me(lhs, scope) || needs_me(rhs, scope) => {
            if !is_bundle(lhs, scope) {
                scalar(lhs, scope);
                scalar(rhs, scope);
            } else if is_bundle(rhs, scope) {
                // Both bundles: one literal, so no backend sees the `??`.
                if let Some(layout) = layout_in(e, scope) {
                    *e = literal(&layout, e, scope);
                }
            } else {
                let cond = Box::new(field_of(lhs, "valid", scope));
                let then = Box::new(field_of(lhs, "data", scope));
                let mut els = rhs.clone();
                scalar(&mut els, scope);
                *e = expr(ExprKind::IfExpr { cond, then, els }, span);
            }
        }
        ExprKind::Int { .. } | ExprKind::Bool(_) | ExprKind::Ident(_) => {}
        ExprKind::Field { base, .. } | ExprKind::Unary { expr: base, .. } => scalar(base, scope),
        ExprKind::Binary { lhs, rhs, .. } => {
            scalar(lhs, scope);
            scalar(rhs, scope);
        }
        ExprKind::IfExpr { cond, then, els } => {
            scalar(cond, scope);
            scalar(then, scope);
            scalar(els, scope);
        }
        ExprKind::Match { scrutinee, arms } => {
            scalar(scrutinee, scope);
            for arm in arms {
                scalar(&mut arm.value, &arm_scope(&arm.patterns, scope));
            }
        }
        ExprKind::Concat(parts) | ExprKind::ArrayLit(parts) => {
            parts.iter_mut().for_each(|p| scalar(p, scope));
        }
        ExprKind::Replicate { count, parts } => {
            scalar(count, scope);
            parts.iter_mut().for_each(|p| scalar(p, scope));
        }
        ExprKind::Index { base, index } => {
            scalar(base, scope);
            scalar(index, scope);
        }
        ExprKind::Slice { base, hi, lo } => {
            scalar(base, scope);
            scalar(hi, scope);
            scalar(lo, scope);
        }
        ExprKind::Call { args, .. } | ExprKind::EnumConstruct { args, .. } => {
            args.iter_mut().for_each(|a| scalar(a, scope));
        }
        ExprKind::BundleLit(inits) => inits.iter_mut().for_each(|i| scalar(&mut i.value, scope)),
    }
}

/// The layout of the bundle value `e`, when a `fn` signature or a packed name
/// gives one.
fn layout_in(e: &Expr, scope: &Scope) -> Option<Layout> {
    match &e.kind {
        ExprKind::Ident(n) => scope.packed.get(n).cloned(),
        ExprKind::FnCall { name, .. } => scope.sigs.get(&name.name)?.ret.clone(),
        ExprKind::IfExpr { then, els, .. } => {
            layout_in(then, scope).or_else(|| layout_in(els, scope))
        }
        ExprKind::Match { arms, .. } => arms
            .iter()
            .find_map(|a| layout_in(&a.value, &arm_scope(&a.patterns, scope))),
        ExprKind::Binary {
            op: BinOp::Coalesce,
            lhs,
            rhs,
        } => layout_in(lhs, scope).or_else(|| layout_in(rhs, scope)),
        _ => None,
    }
}

/// The layout of a bundle `let`: its value's own, else (a literal) the first of
/// the result and the parameters with the same fields, as the checker chose.
fn let_layout(value: &Expr, shapes: &[Layout], scope: &Scope) -> Option<Layout> {
    if let Some(layout) = layout_in(value, scope) {
        return Some(layout);
    }
    let inits = first_literal(value)?;
    shapes
        .iter()
        .find(|s| {
            s.len() == inits.len()
                && inits
                    .iter()
                    .all(|i| s.iter().any(|f| f.name == i.name.name))
        })
        .cloned()
}

fn first_literal(e: &Expr) -> Option<&[FieldInit]> {
    match &e.kind {
        ExprKind::BundleLit(inits) => Some(inits),
        ExprKind::IfExpr { then, els, .. } => first_literal(then).or_else(|| first_literal(els)),
        ExprKind::Match { arms, .. } => arms.iter().find_map(|a| first_literal(&a.value)),
        _ => None,
    }
}

fn rewrite_fn(f: &mut FuncDecl, mut scope: Scope) {
    let sig = scope.sigs.get(&f.name.name);
    let ret = sig.and_then(|s| s.ret.as_ref());
    let mut shapes: Vec<Layout> = ret.into_iter().cloned().collect();
    if let Some(sig) = sig {
        for (p, layout) in f.params.iter_mut().zip(&sig.params) {
            if let Some(layout) = layout {
                p.ty = bits_ty(total(layout), false, p.span);
                shapes.push(layout.clone());
                scope.packed.insert(p.name.name.clone(), layout.clone());
            }
        }
    }
    rewrite_stmts(&mut f.stmts, &mut scope, &shapes, ret);
    result(&mut f.tail, &scope, ret);
    if let Some(ret) = ret {
        f.ret = bits_ty(total(ret), false, f.name.span);
    }
}

/// A `return` value or the tail.
fn result(e: &mut Expr, scope: &Scope, ret: Option<&Layout>) {
    match ret {
        Some(layout) => *e = packed(e, layout, scope),
        None => scalar(e, scope),
    }
}

fn rewrite_stmts(stmts: &mut [FnStmt], scope: &mut Scope, shapes: &[Layout], ret: Option<&Layout>) {
    for stmt in stmts {
        match stmt {
            FnStmt::Let(local) => {
                if is_bundle(&local.value, scope)
                    && let Some(layout) = let_layout(&local.value, shapes, scope)
                {
                    local.value = packed(&local.value, &layout, scope);
                    local.inferred_width.set(Some(total(&layout)));
                    scope.packed.insert(local.name.name.clone(), layout);
                } else {
                    scalar(&mut local.value, scope);
                    scope.packed.remove(&local.name.name);
                }
            }
            FnStmt::If { cond, then, els } => {
                scalar(cond, scope);
                rewrite_stmts(then, &mut scope.clone(), shapes, ret);
                if let Some(els) = els {
                    rewrite_stmts(els, &mut scope.clone(), shapes, ret);
                }
            }
            FnStmt::Return(e) => result(e, scope, ret),
            FnStmt::Loop { var, body, .. } | FnStmt::ForEach { var, body, .. } => {
                let mut inner = scope.clone();
                inner.packed.remove(&var.name);
                rewrite_stmts(body, &mut inner, shapes, ret);
            }
            FnStmt::Error(_) => {}
        }
    }
}

fn rewrite_seq(body: &mut [SeqStmt], scope: &Scope) {
    for stmt in body {
        match stmt {
            SeqStmt::Assign { lhs, rhs } => {
                if let Some((i, hi)) = &mut lhs.index {
                    scalar(i, scope);
                    if let Some(hi) = hi {
                        scalar(hi, scope);
                    }
                }
                scalar(rhs, scope);
            }
            SeqStmt::If { cond, then, els } => {
                scalar(cond, scope);
                rewrite_seq(then, scope);
                if let Some(els) = els {
                    rewrite_seq(els, scope);
                }
            }
            SeqStmt::Default { val, .. } => scalar(val, scope),
            SeqStmt::Loop { body, .. } | SeqStmt::ForEach { body, .. } => rewrite_seq(body, scope),
            SeqStmt::Assert(a) => scalar(&mut a.cond, scope),
            SeqStmt::Cover(c) => scalar(&mut c.cond, scope),
            SeqStmt::Error(_) => {}
        }
    }
}

fn rewrite_items(items: &mut [ModuleItem], scope: &Scope) {
    for item in items {
        match item {
            ModuleItem::Wire { init, .. } => scalar(init, scope),
            ModuleItem::Reg { reset, .. } => scalar(reset, scope),
            ModuleItem::Drive { lhs, rhs } => {
                if let Some((i, _)) = &mut lhs.index {
                    scalar(i, scope);
                }
                scalar(rhs, scope);
            }
            ModuleItem::Inst(inst) => inst
                .conns
                .iter_mut()
                .for_each(|c| scalar(&mut c.signal, scope)),
            ModuleItem::On(on) => rewrite_seq(&mut on.body, scope),
            ModuleItem::Repeat(r) => rewrite_items(&mut r.items, scope),
            ModuleItem::ForEach(f) => rewrite_items(&mut f.items, scope),
            ModuleItem::SyncLoop(l) => rewrite_seq(&mut l.body, scope),
            ModuleItem::ConstIf { then, els, .. } => {
                rewrite_items(then, scope);
                if let Some(els) = els {
                    rewrite_items(els, scope);
                }
            }
            ModuleItem::BundleDestructure { expr, .. } => scalar(expr, scope),
            ModuleItem::Assert(a) => scalar(&mut a.cond, scope),
            ModuleItem::Cover(c) => scalar(&mut c.cond, scope),
            _ => {}
        }
    }
}
