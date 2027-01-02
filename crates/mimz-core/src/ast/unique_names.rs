//! Every loop, `foreach` and `match` variable gets a name nothing else has,
//! `name$vN`, before any backend runs.

use super::*;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// Counted loop or `match` binding: a plain value, never has fields.
    Value,
    /// `foreach` element: may be a bundle.
    Element,
}

struct Unique {
    /// Innermost last: source name, new name.
    scope: Vec<(String, String, Kind)>,
    fresh: u32,
}

pub(super) fn unique_names(files: &[File]) -> Option<Vec<File>> {
    let mut out = files.to_vec();
    let mut u = Unique {
        scope: Vec::new(),
        fresh: 0,
    };
    for item in out.iter_mut().flat_map(|f| &mut f.items) {
        match item {
            TopItem::Module(m) => u.items(&mut m.items),
            TopItem::Func(f) => u.in_scope(|u| {
                for p in &f.params {
                    u.keep(&p.name);
                }
                u.fn_stmts(&mut f.stmts);
                u.expr(&mut f.tail);
            }),
            _ => {}
        }
    }
    (u.fresh > 0).then_some(out)
}

impl Unique {
    fn in_scope(&mut self, f: impl FnOnce(&mut Self)) {
        let n = self.scope.len();
        f(self);
        self.scope.truncate(n);
    }
    fn bind(&mut self, v: &mut Ident, kind: Kind) {
        self.fresh += 1;
        let new = format!("{}$v{}", v.name, self.fresh);
        self.scope.push((v.name.clone(), new.clone(), kind));
        v.name = new;
    }
    /// A declaration that keeps its name hides an outer variable of it.
    fn keep(&mut self, v: &Ident) {
        self.scope
            .push((v.name.clone(), v.name.clone(), Kind::Value));
    }
    fn read(&self, n: &mut String, base_of_field: bool) {
        if let Some((_, new, kind)) = self.scope.iter().rev().find(|(o, ..)| o == n)
            && !(base_of_field && *kind == Kind::Value)
        {
            *n = new.clone();
        }
    }
    fn opt(&mut self, items: &mut Option<Vec<ModuleItem>>) {
        if let Some(i) = items {
            self.items(i);
        }
    }
    fn source(&mut self, s: &mut ForEachSource) -> Kind {
        match s {
            ForEachSource::Range { lo, hi } => {
                self.expr(lo);
                self.expr(hi);
                Kind::Value
            }
            // Always a signal, parameter or `let`, as the checker reads it.
            ForEachSource::Elements(_) => Kind::Element,
        }
    }
    fn items(&mut self, items: &mut [ModuleItem]) {
        for it in items {
            match it {
                ModuleItem::Wire { init, .. } => self.expr(init),
                ModuleItem::Reg { reset, .. } => self.expr(reset),
                ModuleItem::Mem { init, .. } => self.expr(init),
                ModuleItem::Inst(i) => {
                    i.index.iter_mut().for_each(|e| self.expr(e));
                    i.args.iter_mut().for_each(|a| self.expr(&mut a.value));
                    i.conns.iter_mut().for_each(|c| self.expr(&mut c.signal));
                }
                ModuleItem::On(on) => self.seq(&mut on.body),
                ModuleItem::Drive { lhs, rhs } => {
                    self.lvalue(lhs);
                    self.expr(rhs);
                }
                ModuleItem::Repeat(r) => {
                    self.expr(&mut r.lo);
                    self.expr(&mut r.hi);
                    self.in_scope(|u| {
                        u.bind(&mut r.var, Kind::Value);
                        u.items(&mut r.items);
                    });
                }
                ModuleItem::ForEach(fe) => {
                    let kind = self.source(&mut fe.source);
                    self.in_scope(|u| {
                        u.bind(&mut fe.var, kind);
                        u.items(&mut fe.items);
                    });
                }
                ModuleItem::SyncLoop(sl) => {
                    self.expr(&mut sl.lo);
                    self.expr(&mut sl.hi);
                    self.expr(&mut sl.result_init);
                    self.in_scope(|u| {
                        u.keep(&sl.result_name);
                        u.bind(&mut sl.var, Kind::Value);
                        u.seq(&mut sl.body);
                    });
                }
                ModuleItem::ConstIf {
                    cond, then, els, ..
                } => {
                    self.expr(cond);
                    self.items(then);
                    self.opt(els);
                }
                ModuleItem::BundleDestructure { expr, .. } => self.expr(expr),
                ModuleItem::Assert(a) => self.expr(&mut a.cond),
                ModuleItem::Cover(c) => self.expr(&mut c.cond),
                ModuleItem::Port { .. }
                | ModuleItem::Clock(_)
                | ModuleItem::Reset { .. }
                | ModuleItem::Const(_)
                | ModuleItem::Enum(_)
                | ModuleItem::Error(_) => {}
            }
        }
    }
    /// The target is the signal, whatever a variable is called (BUG-202).
    fn lvalue(&mut self, l: &mut LValue) {
        if let Some((i, j)) = &mut l.index {
            self.expr(i);
            j.iter_mut().for_each(|j| self.expr(j));
        }
    }
    fn seq(&mut self, body: &mut [SeqStmt]) {
        for s in body {
            match s {
                SeqStmt::Assign { lhs, rhs } => {
                    self.lvalue(lhs);
                    self.expr(rhs);
                }
                SeqStmt::If { cond, then, els } => {
                    self.expr(cond);
                    self.seq(then);
                    if let Some(e) = els {
                        self.seq(e);
                    }
                }
                SeqStmt::Default { val, .. } => self.expr(val),
                SeqStmt::Loop {
                    var, lo, hi, body, ..
                } => {
                    self.expr(lo);
                    self.expr(hi);
                    self.in_scope(|u| {
                        u.bind(var, Kind::Value);
                        u.seq(body);
                    });
                }
                SeqStmt::ForEach {
                    var, source, body, ..
                } => {
                    let kind = self.source(source);
                    self.in_scope(|u| {
                        u.bind(var, kind);
                        u.seq(body);
                    });
                }
                SeqStmt::Assert(a) => self.expr(&mut a.cond),
                SeqStmt::Cover(c) => self.expr(&mut c.cond),
                SeqStmt::Error(_) => {}
            }
        }
    }
    fn fn_stmts(&mut self, stmts: &mut [FnStmt]) {
        for s in stmts {
            match s {
                FnStmt::Let(l) => {
                    self.expr(&mut l.value);
                    self.keep(&l.name);
                }
                FnStmt::If { cond, then, els } => {
                    self.expr(cond);
                    self.in_scope(|u| u.fn_stmts(then));
                    if let Some(e) = els {
                        self.in_scope(|u| u.fn_stmts(e));
                    }
                }
                FnStmt::Return(e) => self.expr(e),
                FnStmt::Loop {
                    var, lo, hi, body, ..
                } => {
                    self.expr(lo);
                    self.expr(hi);
                    self.in_scope(|u| {
                        u.bind(var, Kind::Value);
                        u.fn_stmts(body);
                    });
                }
                FnStmt::ForEach {
                    var, source, body, ..
                } => {
                    let kind = self.source(source);
                    self.in_scope(|u| {
                        match kind {
                            Kind::Value => u.bind(var, kind),
                            // A `reg` of its own, which `fn_lower` names.
                            Kind::Element => u.keep(var),
                        }
                        u.fn_stmts(body);
                    });
                }
                FnStmt::Error(_) => {}
            }
        }
    }
    fn all(&mut self, e: &mut [Expr]) {
        e.iter_mut().for_each(|e| self.expr(e));
    }
    fn expr(&mut self, e: &mut Expr) {
        match &mut e.kind {
            ExprKind::Ident(n) => self.read(n, false),
            ExprKind::Int { .. } | ExprKind::Bool(_) => {}
            ExprKind::Field { base, .. } => match &mut base.kind {
                ExprKind::Ident(n) => self.read(n, true),
                ExprKind::Index { base: b, index } if matches!(b.kind, ExprKind::Ident(_)) => {
                    if let ExprKind::Ident(n) = &mut b.kind {
                        self.read(n, true);
                    }
                    self.expr(index);
                }
                _ => self.expr(base),
            },
            ExprKind::Unary { expr, .. } => self.expr(expr),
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
                    self.in_scope(|u| {
                        // Alternatives bind the same names (E0808).
                        let mut first: Vec<(String, String)> = Vec::new();
                        for p in &mut arm.patterns {
                            let Pattern::Variant { bindings, .. } = p else {
                                continue;
                            };
                            for b in bindings {
                                match first.iter().find(|(o, _)| *o == b.name) {
                                    Some((_, new)) => b.name = new.clone(),
                                    None => {
                                        let old = b.name.clone();
                                        u.bind(b, Kind::Value);
                                        first.push((old, b.name.clone()));
                                    }
                                }
                            }
                        }
                        u.expr(&mut arm.value);
                    });
                }
            }
            ExprKind::Concat(p) | ExprKind::ArrayLit(p) => self.all(p),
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
            ExprKind::BundleLit(f) => f.iter_mut().for_each(|f| self.expr(&mut f.value)),
        }
    }
}
