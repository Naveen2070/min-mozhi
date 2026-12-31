//! A `fn` that takes or returns a bundle, rewritten into `fn`s over plain
//! values, so no backend needs to know about it (BUG-10).
//!
//! `fn f(p: B) -> B` becomes one `fn __mimz_f_x(p_a, p_b)` per field `x` of
//! the result, and a call `f(w)` becomes the bundle literal of those calls.
//! A Verilog `function` returns one value, hence one per field.

use std::collections::HashMap;

use super::bundle_lower::{bundle_field_of, fields_of};
use super::{
    BinOp, Expr, ExprKind, FieldInit, File, FnParam, FnStmt, FuncDecl, Ident, ModuleItem, SeqStmt,
    TopItem, Type,
};
use crate::span::Span;

type Fields = Vec<(Ident, Type)>;

/// The bundle-typed parts of one `fn`'s signature.
struct Sig {
    /// Per parameter: its fields, if it is a bundle.
    params: Vec<Option<Fields>>,
    /// The result's fields, if it is a bundle.
    ret: Option<Fields>,
}

/// What a `fn` body name stands for, when it is not a plain value.
#[derive(Clone)]
struct Scope<'a> {
    sigs: &'a HashMap<String, Sig>,
    /// Bundle-typed parameters and `let`s, each as the value that replaces it.
    names: HashMap<String, Expr>,
}

/// The files with every bundle-typed `fn` signature split, or `None` when
/// there is none.
pub fn lower_bundle_fns(files: &[File]) -> Option<Vec<File>> {
    let mut sigs = HashMap::new();
    for (fi, file) in files.iter().enumerate() {
        for item in &file.items {
            let TopItem::Func(f) = item else { continue };
            let params: Vec<_> = f
                .params
                .iter()
                .map(|p| fields_of(&p.ty, files, fi))
                .collect();
            let ret = fields_of(&f.ret, files, fi);
            if ret.is_some() || params.iter().any(Option::is_some) {
                sigs.insert(f.name.name.clone(), Sig { params, ret });
            }
        }
    }
    if sigs.is_empty() {
        return None;
    }
    let scope = Scope {
        sigs: &sigs,
        names: HashMap::new(),
    };
    let mut out = files.to_vec();
    for file in &mut out {
        let mut items = Vec::new();
        for mut item in std::mem::take(&mut file.items) {
            match &mut item {
                TopItem::Func(f) => {
                    items.extend(split_fn(f, &scope).into_iter().map(TopItem::Func));
                    continue;
                }
                TopItem::Module(m) => rewrite_items(&mut m.items, &scope),
                _ => {}
            }
            items.push(item);
        }
        file.items = items;
    }
    Some(out)
}

fn part_fn(name: &str, field: &str) -> String {
    format!("__mimz_{name}_{field}")
}

fn ident(name: String, span: Span) -> Expr {
    Expr {
        kind: ExprKind::Ident(name),
        span,
    }
}

fn literal(fields: &Fields, span: Span, value: impl Fn(&Ident) -> Expr) -> Expr {
    let inits = fields
        .iter()
        .map(|(f, _)| FieldInit {
            name: f.clone(),
            value: value(f),
            span,
        })
        .collect();
    Expr {
        kind: ExprKind::BundleLit(inits),
        span,
    }
}

/// Whether `e` is, or chooses between, bundle literals.
fn is_bundle(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::BundleLit(_) => true,
        ExprKind::IfExpr { then, els, .. } => is_bundle(then) || is_bundle(els),
        ExprKind::Match { arms, .. } => arms.iter().any(|a| is_bundle(&a.value)),
        ExprKind::Binary {
            op: BinOp::Coalesce,
            lhs,
            rhs,
        } => is_bundle(lhs) && is_bundle(rhs),
        _ => false,
    }
}

fn split_fn(f: &FuncDecl, outer: &Scope) -> Vec<FuncDecl> {
    let mut scope = outer.clone();
    let mut params = Vec::new();
    let sig = outer.sigs.get(&f.name.name);
    for (i, p) in f.params.iter().enumerate() {
        match sig.and_then(|s| s.params[i].as_ref()) {
            Some(fields) => {
                let part = |field: &Ident| format!("{}_{}", p.name.name, field.name);
                for (field, ty) in fields {
                    params.push(FnParam {
                        name: Ident {
                            name: part(field),
                            span: p.span,
                        },
                        ty: ty.clone(),
                        span: p.span,
                    });
                }
                let value = literal(fields, p.span, |field| ident(part(field), p.span));
                scope.names.insert(p.name.name.clone(), value);
            }
            None => params.push(p.clone()),
        }
    }
    let mut stmts = f.stmts.clone();
    let mut tail = f.tail.clone();
    rewrite_fn_stmts(&mut stmts, &mut scope);
    rewrite(&mut tail, &scope);
    let Some(ret) = sig.and_then(|s| s.ret.as_ref()) else {
        return vec![FuncDecl {
            params,
            stmts,
            tail,
            ..f.clone()
        }];
    };
    ret.iter()
        .map(|(field, ty)| {
            let mut stmts = stmts.clone();
            return_field(&mut stmts, &field.name);
            FuncDecl {
                name: Ident {
                    name: part_fn(&f.name.name, &field.name),
                    span: f.name.span,
                },
                params: params.clone(),
                ret: ty.clone(),
                stmts,
                tail: bundle_field_of(&tail, &field.name, tail.span),
                span: f.span,
            }
        })
        .collect()
}

fn return_field(stmts: &mut [FnStmt], field: &str) {
    for stmt in stmts {
        match stmt {
            FnStmt::Return(e) => *e = bundle_field_of(e, field, e.span),
            FnStmt::If { then, els, .. } => {
                return_field(then, field);
                if let Some(els) = els {
                    return_field(els, field);
                }
            }
            FnStmt::Loop { body, .. } | FnStmt::ForEach { body, .. } => return_field(body, field),
            FnStmt::Let(_) | FnStmt::Error(_) => {}
        }
    }
}

/// Rewrites a statement list, dropping each bundle `let`: its uses take the
/// value instead, since a Verilog local holds one value.
fn rewrite_fn_stmts(stmts: &mut Vec<FnStmt>, scope: &mut Scope) {
    stmts.retain_mut(|stmt| {
        match stmt {
            FnStmt::Let(local) => {
                rewrite(&mut local.value, scope);
                if is_bundle(&local.value) {
                    scope
                        .names
                        .insert(local.name.name.clone(), local.value.clone());
                    return false;
                }
                scope.names.remove(&local.name.name);
            }
            FnStmt::If { cond, then, els } => {
                rewrite(cond, scope);
                rewrite_fn_stmts(then, &mut scope.clone());
                if let Some(els) = els {
                    rewrite_fn_stmts(els, &mut scope.clone());
                }
            }
            FnStmt::Return(e) => rewrite(e, scope),
            FnStmt::Loop { body, .. } | FnStmt::ForEach { body, .. } => {
                rewrite_fn_stmts(body, &mut scope.clone());
            }
            FnStmt::Error(_) => {}
        }
        true
    });
}

fn rewrite(e: &mut Expr, scope: &Scope) {
    let span = e.span;
    match &mut e.kind {
        ExprKind::Ident(name) => {
            if let Some(value) = scope.names.get(name) {
                *e = value.clone();
            }
            return;
        }
        ExprKind::Int { .. } | ExprKind::Bool(_) => {}
        ExprKind::Field { base, .. } | ExprKind::Unary { expr: base, .. } => rewrite(base, scope),
        ExprKind::Binary { lhs, rhs, .. } => {
            rewrite(lhs, scope);
            rewrite(rhs, scope);
        }
        ExprKind::IfExpr { cond, then, els } => {
            rewrite(cond, scope);
            rewrite(then, scope);
            rewrite(els, scope);
        }
        ExprKind::Match { scrutinee, arms } => {
            rewrite(scrutinee, scope);
            for arm in arms {
                rewrite(&mut arm.value, scope);
            }
        }
        ExprKind::Concat(parts) | ExprKind::ArrayLit(parts) => {
            parts.iter_mut().for_each(|p| rewrite(p, scope));
        }
        ExprKind::Replicate { count, parts } => {
            rewrite(count, scope);
            parts.iter_mut().for_each(|p| rewrite(p, scope));
        }
        ExprKind::Index { base, index } => {
            rewrite(base, scope);
            rewrite(index, scope);
        }
        ExprKind::Slice { base, hi, lo } => {
            rewrite(base, scope);
            rewrite(hi, scope);
            rewrite(lo, scope);
        }
        ExprKind::Call { args, .. }
        | ExprKind::FnCall { args, .. }
        | ExprKind::EnumConstruct { args, .. } => args.iter_mut().for_each(|a| rewrite(a, scope)),
        ExprKind::BundleLit(inits) => inits.iter_mut().for_each(|i| rewrite(&mut i.value, scope)),
    }
    match &e.kind {
        ExprKind::Field { base, field } if is_bundle(base) => {
            *e = bundle_field_of(base, &field.name, span);
        }
        // `b ?? fallback`, where `b` was a bundle name: read its fields.
        ExprKind::Binary {
            op: BinOp::Coalesce,
            lhs,
            rhs,
        } if is_bundle(lhs) && !is_bundle(rhs) => {
            *e = Expr {
                kind: ExprKind::IfExpr {
                    cond: Box::new(bundle_field_of(lhs, "valid", span)),
                    then: Box::new(bundle_field_of(lhs, "data", span)),
                    els: rhs.clone(),
                },
                span,
            };
        }
        ExprKind::FnCall { name, args } => {
            let Some(sig) = scope.sigs.get(&name.name) else {
                return;
            };
            let mut flat = Vec::new();
            for (arg, fields) in args.iter().zip(&sig.params) {
                match fields {
                    Some(fields) => flat.extend(
                        fields
                            .iter()
                            .map(|(f, _)| bundle_field_of(arg, &f.name, arg.span)),
                    ),
                    None => flat.push(arg.clone()),
                }
            }
            let call = |name: Ident| Expr {
                kind: ExprKind::FnCall {
                    name,
                    args: flat.clone(),
                },
                span,
            };
            *e = match &sig.ret {
                Some(ret) => literal(ret, span, |field| {
                    let mut part = name.clone();
                    part.name = part_fn(&name.name, &field.name);
                    call(part)
                }),
                None => call(name.clone()),
            };
        }
        _ => {}
    }
}

fn rewrite_seq(body: &mut [SeqStmt], scope: &Scope) {
    for stmt in body {
        match stmt {
            SeqStmt::Assign { lhs, rhs } => {
                if let Some((i, hi)) = &mut lhs.index {
                    rewrite(i, scope);
                    if let Some(hi) = hi {
                        rewrite(hi, scope);
                    }
                }
                rewrite(rhs, scope);
            }
            SeqStmt::If { cond, then, els } => {
                rewrite(cond, scope);
                rewrite_seq(then, scope);
                if let Some(els) = els {
                    rewrite_seq(els, scope);
                }
            }
            SeqStmt::Default { val, .. } => rewrite(val, scope),
            SeqStmt::Loop { body, .. } | SeqStmt::ForEach { body, .. } => rewrite_seq(body, scope),
            SeqStmt::Assert(a) => rewrite(&mut a.cond, scope),
            SeqStmt::Cover(c) => rewrite(&mut c.cond, scope),
            SeqStmt::Error(_) => {}
        }
    }
}

fn rewrite_items(items: &mut [ModuleItem], scope: &Scope) {
    for item in items {
        match item {
            ModuleItem::Wire { init, .. } => rewrite(init, scope),
            ModuleItem::Reg { reset, .. } => rewrite(reset, scope),
            ModuleItem::Drive { lhs, rhs } => {
                if let Some((i, _)) = &mut lhs.index {
                    rewrite(i, scope);
                }
                rewrite(rhs, scope);
            }
            ModuleItem::Inst(inst) => inst
                .conns
                .iter_mut()
                .for_each(|c| rewrite(&mut c.signal, scope)),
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
            ModuleItem::BundleDestructure { expr, .. } => rewrite(expr, scope),
            ModuleItem::Assert(a) => rewrite(&mut a.cond, scope),
            ModuleItem::Cover(c) => rewrite(&mut c.cond, scope),
            _ => {}
        }
    }
}
