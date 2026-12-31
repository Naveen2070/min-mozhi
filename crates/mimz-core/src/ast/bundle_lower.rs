//! Bundle-typed state and `let { .. }` rewritten into plain signals, so the
//! checker and both backends handle them with what they already do for a
//! bundle wire (BUG-160, BUG-163).
//!
//! `reg x: B = {a: 0, b: 1}` becomes one hidden `reg` per field and a bundle
//! `wire x` over them; `x <- e` becomes one assignment per field. Every read
//! of `x` or `x.a` then reads that wire.

use std::collections::HashMap;

use super::{
    Arm, BinOp, BundleDecl, Expr, ExprKind, File, Ident, LValue, Module, ModuleItem, NamedArg,
    QualIdent, SeqStmt, TopItem, Type, builtin_valid_bundles,
};
use crate::span::Span;

/// Field `field` of the bundle-typed expression `expr`, pushed down through
/// literals, `??`, `if` and `match`.
pub fn bundle_field_of(expr: &Expr, field: &str, span: Span) -> Expr {
    let make = |kind| Expr { kind, span };
    let part = |e: &Expr| bundle_field_of(e, field, span);
    match &expr.kind {
        // `merged.valid = lhs.valid || rhs.valid`; every other field comes
        // from whichever side is valid.
        ExprKind::Binary {
            op: BinOp::Coalesce,
            lhs,
            rhs,
        } => {
            let then = if field == "valid" {
                make(ExprKind::Bool(true))
            } else {
                part(lhs)
            };
            make(ExprKind::IfExpr {
                cond: Box::new(bundle_field_of(lhs, "valid", span)),
                then: Box::new(then),
                els: Box::new(part(rhs)),
            })
        }
        ExprKind::IfExpr { cond, then, els } => make(ExprKind::IfExpr {
            cond: cond.clone(),
            then: Box::new(part(then)),
            els: Box::new(part(els)),
        }),
        ExprKind::Match { scrutinee, arms } => make(ExprKind::Match {
            scrutinee: scrutinee.clone(),
            arms: arms
                .iter()
                .map(|a| Arm {
                    patterns: a.patterns.clone(),
                    value: part(&a.value),
                })
                .collect(),
        }),
        ExprKind::BundleLit(inits) if inits.iter().any(|i| i.name.name == field) => inits
            .iter()
            .find(|i| i.name.name == field)
            .map(|i| i.value.clone())
            .unwrap_or_else(|| expr.clone()),
        _ => make(ExprKind::Field {
            base: Box::new(expr.clone()),
            field: Ident {
                name: field.to_string(),
                span,
            },
        }),
    }
}

/// The files with every rewrite a backend needs before it sees them (loop and
/// `match` variables get names of their own, then what the names in each `fn`
/// stand for, then bundle `fn`s (BUG-10), then bundle registers and
/// destructures), or `None` when there is nothing to rewrite.
pub fn lower_for_backend(files: &[File]) -> Option<Vec<File>> {
    if let Some(unique) = super::unique_names::unique_names(files) {
        return Some(lower_settled(&unique).unwrap_or(unique));
    }
    lower_settled(files)
}

fn lower_settled(files: &[File]) -> Option<Vec<File>> {
    let settled = super::fn_lower::lower_fns(files);
    let base = settled.as_deref().unwrap_or(files);
    match super::lower_bundle_fns(base) {
        Some(fns) => Some(lower(&fns, true).unwrap_or(fns)),
        None => lower(base, true).or(settled),
    }
}

/// Only the destructures, for the checker: it judges a register as written.
pub fn lower_destructures(files: &[File]) -> Option<Vec<File>> {
    lower(files, false)
}

fn lower(files: &[File], regs: bool) -> Option<Vec<File>> {
    let mut out: Option<Vec<File>> = None;
    for (fi, file) in files.iter().enumerate() {
        for (ii, item) in file.items.iter().enumerate() {
            let TopItem::Module(m) = item else { continue };
            if !needs_lowering(&m.items, files, fi, regs) {
                continue;
            }
            let lowered = lower_module(m, files, fi, regs);
            out.get_or_insert_with(|| files.to_vec())[fi].items[ii] = TopItem::Module(lowered);
        }
    }
    out
}

fn needs_lowering(items: &[ModuleItem], files: &[File], fi: usize, regs: bool) -> bool {
    items.iter().any(|item| match item {
        ModuleItem::Reg { ty, .. } => {
            regs && is_split_reg(item) && fields_of(ty, files, fi).is_some()
        }
        ModuleItem::BundleDestructure { .. } => true,
        ModuleItem::ConstIf { then, els, .. } => {
            needs_lowering(then, files, fi, regs)
                || els
                    .as_deref()
                    .is_some_and(|e| needs_lowering(e, files, fi, regs))
        }
        _ => false,
    })
}

fn is_split_reg(item: &ModuleItem) -> bool {
    matches!(item, ModuleItem::Reg { reset, .. }
        if matches!(reset.kind, ExprKind::BundleLit(_)))
}

/// The bundle `name` refers to from file `fi`: the resolved file, else its
/// own, else the first that declares it.
fn find_bundle<'a>(name: &QualIdent, files: &'a [File], fi: usize) -> Option<&'a BundleDecl> {
    let in_file = |f: &'a File| {
        f.items.iter().find_map(|i| match i {
            TopItem::Bundle(b) if b.name.name == name.name.name => Some(b),
            _ => None,
        })
    };
    name.resolved_file
        .get()
        .and_then(|i| files.get(i))
        .and_then(in_file)
        .or_else(|| files.get(fi).and_then(in_file))
        .or_else(|| files.iter().find_map(in_file))
        .or_else(|| {
            builtin_valid_bundles()
                .into_iter()
                .find(|b| b.name.name == name.name.name)
        })
}

/// `(field, type)` of a bundle type, the bundle's parameters replaced by the
/// arguments (or defaults); `None` for any other type.
pub(super) fn fields_of(ty: &Type, files: &[File], fi: usize) -> Option<Vec<(Ident, Type)>> {
    let (name, args): (&QualIdent, &[NamedArg]) = match ty {
        Type::Bundle { name, args } => (name, args),
        Type::Named(name) => (name, &[]),
        _ => return None,
    };
    let decl = find_bundle(name, files, fi)?;
    let mut params: HashMap<&str, Expr> = HashMap::new();
    for p in &decl.params {
        let value = args
            .iter()
            .find(|a| a.name.name == p.name.name)
            .map(|a| a.value.clone())
            .or_else(|| p.default.clone());
        if let Some(value) = value {
            params.insert(&p.name.name, value);
        }
    }
    Some(
        decl.fields
            .iter()
            .map(|f| {
                let ty = match &f.ty {
                    Type::Bits(w) => Type::Bits(Box::new(substitute(w, &params))),
                    Type::Signed(w) => Type::Signed(Box::new(substitute(w, &params))),
                    other => other.clone(),
                };
                (f.name.clone(), ty)
            })
            .collect(),
    )
}

fn substitute(e: &Expr, params: &HashMap<&str, Expr>) -> Expr {
    let sub = |e: &Expr| Box::new(substitute(e, params));
    let kind = match &e.kind {
        ExprKind::Ident(n) => return params.get(n.as_str()).unwrap_or(e).clone(),
        ExprKind::Unary { op, expr } => ExprKind::Unary {
            op: *op,
            expr: sub(expr),
        },
        ExprKind::Binary { op, lhs, rhs } => ExprKind::Binary {
            op: *op,
            lhs: sub(lhs),
            rhs: sub(rhs),
        },
        ExprKind::Call { func, args } => ExprKind::Call {
            func: *func,
            args: args.iter().map(|a| substitute(a, params)).collect(),
        },
        other => other.clone(),
    };
    Expr { kind, span: e.span }
}

/// A module's bundle-typed signals and the registers being split.
#[derive(Default)]
pub(super) struct Signals {
    pub(super) bundles: HashMap<String, Vec<(Ident, Type)>>,
    regs: HashMap<String, Vec<Ident>>,
}

impl Signals {
    pub(super) fn collect(&mut self, items: &[ModuleItem], files: &[File], fi: usize, regs: bool) {
        for item in items {
            match item {
                ModuleItem::Port { name, ty, .. }
                | ModuleItem::Wire { name, ty, .. }
                | ModuleItem::Reg { name, ty, .. } => {
                    let Some(fields) = fields_of(ty, files, fi) else {
                        continue;
                    };
                    // Only a literal reset splits; anything else is left
                    // for the checker or a backend to refuse.
                    if regs && is_split_reg(item) {
                        let names = fields.iter().map(|(f, _)| f.clone()).collect();
                        self.regs.insert(name.name.clone(), names);
                    }
                    self.bundles.insert(name.name.clone(), fields);
                }
                ModuleItem::ConstIf { then, els, .. } => {
                    self.collect(then, files, fi, regs);
                    if let Some(els) = els {
                        self.collect(els, files, fi, regs);
                    }
                }
                _ => {}
            }
        }
    }
}

fn lower_module(m: &Module, files: &[File], fi: usize, regs: bool) -> Module {
    let mut signals = Signals::default();
    signals.collect(&m.items, files, fi, regs);
    let mut out = m.clone();
    out.items = lower_items(&m.items, &signals);
    out
}

/// The hidden register holding `field` of the bundle register `reg`.
fn part_name(reg: &str, field: &str) -> String {
    format!("__mimz_{reg}_{field}")
}

fn lower_items(items: &[ModuleItem], signals: &Signals) -> Vec<ModuleItem> {
    let mut out = Vec::new();
    for item in items {
        match item {
            ModuleItem::Reg { name, ty, reset } if signals.regs.contains_key(&name.name) => {
                let mut inits = Vec::new();
                for (field, fty) in &signals.bundles[&name.name] {
                    let part = Ident {
                        name: part_name(&name.name, &field.name),
                        span: name.span,
                    };
                    inits.push(super::FieldInit {
                        name: field.clone(),
                        span: name.span,
                        value: Expr {
                            kind: ExprKind::Ident(part.name.clone()),
                            span: name.span,
                        },
                    });
                    out.push(ModuleItem::Reg {
                        name: part,
                        ty: fty.clone(),
                        reset: bundle_field_of(reset, &field.name, reset.span),
                    });
                }
                out.push(ModuleItem::Wire {
                    name: name.clone(),
                    ty: ty.clone(),
                    init: Expr {
                        kind: ExprKind::BundleLit(inits),
                        span: name.span,
                    },
                    inferred: false,
                });
            }
            ModuleItem::BundleDestructure { bindings, expr, .. } => {
                let source = match &expr.kind {
                    ExprKind::Ident(n) => signals.bundles.get(n),
                    _ => None,
                };
                // Anything wrong is left as written, for the checker to name.
                let typed: Option<Vec<_>> = bindings
                    .iter()
                    .enumerate()
                    .map(|(i, b)| {
                        let repeated = bindings[..i].iter().any(|o| o.name == b.name);
                        let field = source?.iter().find(|(f, _)| f.name == b.name)?;
                        (!repeated).then(|| (b.clone(), field.1.clone()))
                    })
                    .collect();
                match typed {
                    Some(typed) => out.extend(typed.into_iter().map(|(name, ty)| {
                        let init = bundle_field_of(expr, &name.name, name.span);
                        ModuleItem::Wire {
                            name,
                            ty,
                            init,
                            inferred: false,
                        }
                    })),
                    None => out.push(item.clone()),
                }
            }
            ModuleItem::On(on) => {
                let mut on = on.clone();
                on.body = lower_seq(&on.body, signals);
                out.push(ModuleItem::On(on));
            }
            ModuleItem::ConstIf {
                cond,
                then,
                els,
                span,
            } => out.push(ModuleItem::ConstIf {
                cond: cond.clone(),
                then: lower_items(then, signals),
                els: els.as_ref().map(|e| lower_items(e, signals)),
                span: *span,
            }),
            _ => out.push(item.clone()),
        }
    }
    out
}

fn lower_seq(body: &[SeqStmt], signals: &Signals) -> Vec<SeqStmt> {
    let mut out = Vec::new();
    for stmt in body {
        let mut stmt = stmt.clone();
        match &mut stmt {
            SeqStmt::Assign { lhs, rhs } => {
                if let Some(fields) = signals.regs.get(&lhs.base.name) {
                    for field in fields {
                        let mut base = lhs.base.clone();
                        base.name = part_name(&lhs.base.name, &field.name);
                        out.push(SeqStmt::Assign {
                            lhs: LValue {
                                base,
                                index: None,
                                span: lhs.span,
                            },
                            rhs: bundle_field_of(rhs, &field.name, rhs.span),
                        });
                    }
                    continue;
                }
            }
            SeqStmt::If { then, els, .. } => {
                *then = lower_seq(then, signals);
                if let Some(els) = els {
                    *els = lower_seq(els, signals);
                }
            }
            SeqStmt::Loop { body, .. } | SeqStmt::ForEach { body, .. } => {
                *body = lower_seq(body, signals);
            }
            _ => {}
        }
        out.push(stmt);
    }
    out
}
