//! Widths that depend on a module parameter, written as Verilog text.
//!
//! `cur_decls` holds every width at the parameters' DEFAULT values. A wire
//! sized from that number loses bits when an instance overrides a parameter
//! (BUG-99), so a temporary wire over a parametric signal is sized by an
//! expression in the parameters instead.

use super::*;
use crate::emit_verilog::kinds::{
    fn_ret_decl_key, infer_kind, is_constant, mem_elem_decl_key, names_a_parameter,
};
use crate::width_rules::Kind;

/// A width, and whether it names a parameter.
struct Sym {
    text: String,
    depends: bool,
}

impl Sym {
    fn number(n: u32) -> Self {
        Sym {
            text: n.to_string(),
            depends: false,
        }
    }
}

/// The larger of the widths.
fn widest(parts: Vec<Sym>) -> Option<Sym> {
    parts.into_iter().reduce(|a, b| {
        if a.text == b.text {
            return a;
        }
        Sym {
            text: format!("(({0}) > ({1}) ? ({0}) : ({1}))", a.text, b.text),
            depends: a.depends || b.depends,
        }
    })
}

fn total(parts: Vec<Sym>) -> Option<Sym> {
    parts.into_iter().reduce(|a, b| Sym {
        text: format!("({}) + ({})", a.text, b.text),
        depends: a.depends || b.depends,
    })
}

impl Emitter<'_> {
    /// Record the width of signal `name`, declared with type `ty`, if it
    /// names a parameter.
    pub(super) fn note_param_width(&mut self, name: &str, ty: &Type, subst: &HashMap<&str, &Expr>) {
        if let Type::Named(id) = ty {
            if let Some(en) = self.resolve_enum(id)
                && self.enum_is_parametric(en)
            {
                let text = self.enum_total_text(en);
                self.param_widths.insert(name.to_string(), text);
            }
            return;
        }
        let (Type::Bits(e) | Type::Signed(e)) = ty else {
            return;
        };
        let symbolic: HashMap<String, Expr> = subst
            .iter()
            .map(|(n, e)| ((*n).to_string(), (*e).clone()))
            .collect();
        let width = module::funcs::substitute_expr(e, &Env::new(), &symbolic);
        if consteval::eval(&width, &self.env).is_err() {
            let text = self.expr(&width);
            self.param_widths.insert(name.to_string(), text);
        }
    }

    /// A wire of a payload field's width holding `text`, the field's width
    /// being over the parameters.
    pub(super) fn hoist_field(&mut self, ty: &Type, text: String) -> String {
        let (Type::Bits(w) | Type::Signed(w)) = ty else {
            return text;
        };
        let width = self.expr(w);
        self.hoist_counter += 1;
        let name = format!("__mimz_sub_{}", self.hoist_counter);
        self.push_hoisted_decl(&format!("[({width})-1:0]"), &name, &text);
        name
    }

    /// The range of a temporary wire holding `expr`, `width` bits at the
    /// default parameters.
    pub(super) fn hoist_range(&mut self, expr: &Expr, width: u32) -> String {
        match self.param_width(expr) {
            Some(text) => format!("[({text})-1:0]"),
            None => format!("[{}:0]", width.saturating_sub(1)),
        }
    }

    /// Cuts a wrapping result whose width cannot be computed at the default
    /// parameters, such as one over `b[K:0]`, by a wire sized in the
    /// parameters (BUG-112). Anything else is returned as written.
    pub(super) fn hoist_symbolic_wrap(&mut self, expr: &Expr, text: String) -> String {
        let wraps = matches!(
            expr.kind,
            ExprKind::Binary {
                op: BinOp::AddWrap | BinOp::SubWrap | BinOp::MulWrap,
                ..
            }
        );
        if !wraps || self.param_width(expr).is_none() {
            return text;
        }
        let signed = self.symbolic_signed(expr);
        // The width is unused: `param_width` sizes the wire.
        self.hoist_slice_base_if_needed(text, 0, signed, expr)
    }

    /// Whether `expr` is signed, looking past a width that names a parameter.
    pub(super) fn symbolic_signed(&self, expr: &Expr) -> bool {
        if let Some(k) = infer_kind(expr, &self.cur_decls, &self.env) {
            return k.signed;
        }
        match &expr.kind {
            ExprKind::Binary { lhs, rhs, .. } => {
                self.symbolic_signed(lhs) || self.symbolic_signed(rhs)
            }
            ExprKind::Call {
                func: Builtin::Extend | Builtin::Trunc,
                args,
            } => self.symbolic_signed(&args[0]),
            _ => false,
        }
    }

    /// The width of `expr` as Verilog text, if it depends on a parameter.
    pub(super) fn param_width(&mut self, expr: &Expr) -> Option<String> {
        // A `fn` body's names are its own, not the module's.
        if self.in_fn_body {
            return None;
        }
        let decls = Rc::clone(&self.cur_decls);
        let sym = self.sym_width(expr, &decls)?;
        sym.depends.then_some(sym.text)
    }

    fn named_width(&self, key: &str, decls: &HashMap<String, Kind>) -> Option<Sym> {
        if let Some(text) = self.param_widths.get(key) {
            return Some(Sym {
                text: text.clone(),
                depends: true,
            });
        }
        decls.get(key).map(|k| Sym::number(k.width))
    }

    /// `+ - *` of a signal and a constant, or `<<` by a value over parameters.
    fn parameter_operand_width(
        &mut self,
        op: BinOp,
        lhs: &Expr,
        rhs: &Expr,
        decls: &HashMap<String, Kind>,
    ) -> Option<Sym> {
        let over_parameters =
            |e: &Expr, env: &Env| is_constant(e, decls, env) && names_a_parameter(e, env);
        if op == BinOp::Shl {
            if !over_parameters(rhs, &self.env) && !over_parameters(lhs, &self.env) {
                return None;
            }
            // A constant has no declared width: take its value's.
            let value = match self.sym_width(lhs, decls) {
                Some(value) => value,
                None => Sym::number(consteval::eval(lhs, &self.env).ok()?.width),
            };
            return Some(Sym {
                text: format!("({}) + ({})", value.text, self.expr(rhs)),
                depends: true,
            });
        }
        let lossless = matches!(op, BinOp::Add | BinOp::Sub | BinOp::Mul);
        let wraps = matches!(op, BinOp::AddWrap | BinOp::SubWrap | BinOp::MulWrap);
        if !lossless && !wraps {
            return None;
        }
        // A constant beside a signal is as wide as the wider of the two,
        // whether it names a parameter or not: a signal over a parameter
        // may be narrower than it in some instance (BUG-143).
        let (constant, signal) = match (
            is_constant(lhs, decls, &self.env),
            is_constant(rhs, decls, &self.env),
        ) {
            (true, false) => (lhs, rhs),
            (false, true) => (rhs, lhs),
            _ => return None,
        };
        // A wrapping result is the signal's width, unless the constant is a
        // negation: its carry bit can make it the wider one.
        let negation = match &constant.kind {
            ExprKind::Unary {
                op: UnOp::Neg,
                expr,
            } => Some(expr),
            _ => None,
        };
        if wraps && !(negation.is_some() && names_a_parameter(constant, &self.env)) {
            return None;
        }
        let signed = self.symbolic_signed(signal);
        let other = self.sym_width(signal, decls)?;
        let x = self.expr(constant);
        // `width_rules::constant_beside`, written over the parameter.
        let natural = Sym {
            text: if let Some(inner) = negation
                && signed
            {
                format!("$clog2(({}) + 1) + 1", self.expr(inner))
            } else if signed {
                format!("(({x}) < 0 ? $clog2(-({x})) + 1 : $clog2(({x}) + 1) + 1)")
            } else {
                format!("$clog2(({x}) + 1)")
            },
            depends: names_a_parameter(constant, &self.env),
        };
        let depends = other.depends || natural.depends;
        let sibling = other.text.clone();
        let beside = widest(vec![other, natural])?.text;
        if wraps {
            return Some(Sym {
                text: beside,
                depends,
            });
        }
        Some(Sym {
            text: if op == BinOp::Mul {
                format!("({sibling}) + ({beside})")
            } else {
                format!("({beside}) + 1")
            },
            depends,
        })
    }

    fn sym_width(&mut self, expr: &Expr, decls: &HashMap<String, Kind>) -> Option<Sym> {
        let known = infer_kind(expr, decls, &self.env).map(|k| k.width);
        if let ExprKind::Binary { op, lhs, rhs } = &expr.kind
            && let Some(sym) = self.parameter_operand_width(*op, lhs, rhs, decls)
        {
            return Some(sym);
        }
        // The operands that decide this width, and whether they add up.
        let (operands, add): (Vec<&Expr>, bool) = match &expr.kind {
            ExprKind::Ident(name) => return self.named_width(name, decls),
            ExprKind::Field { base, field } => {
                let inst = match &base.kind {
                    ExprKind::Ident(n) => n.clone(),
                    ExprKind::Index { base, index } => {
                        let ExprKind::Ident(n) = &base.kind else {
                            return known.map(Sym::number);
                        };
                        let i = consteval::eval(index, &self.env).ok()?;
                        format!("{n}__{}", i.to_i128_saturating())
                    }
                    _ => return known.map(Sym::number),
                };
                return self.named_width(&format!("{inst}_{}", field.name), decls);
            }
            ExprKind::Index { base, .. } => {
                return match &base.kind {
                    ExprKind::Ident(n) if decls.contains_key(&mem_elem_decl_key(n)) => {
                        self.named_width(&mem_elem_decl_key(n), decls)
                    }
                    _ => known.map(Sym::number),
                };
            }
            ExprKind::FnCall { name, .. } => {
                return self.named_width(&fn_ret_decl_key(&name.name), decls);
            }
            ExprKind::Slice { hi, lo, .. } => {
                if let Some(w) = known
                    && consteval::eval(hi, &self.env).is_ok()
                    && consteval::eval(lo, &self.env).is_ok()
                {
                    return Some(Sym::number(w));
                }
                let (hi, lo) = (self.expr(hi), self.expr(lo));
                return Some(Sym {
                    text: format!("({hi}) - ({lo}) + 1"),
                    depends: true,
                });
            }
            ExprKind::Call {
                func: Builtin::Extend | Builtin::Trunc,
                args,
            } => {
                if let Ok(w) = consteval::eval(&args[1], &self.env) {
                    return Some(Sym::number(w.to_i128_saturating() as u32));
                }
                return Some(Sym {
                    text: self.expr(&args[1]),
                    depends: true,
                });
            }
            ExprKind::Concat(parts) => (parts.iter().collect(), true),
            ExprKind::Replicate { count, parts } => {
                let inner = total(
                    parts
                        .iter()
                        .map(|p| self.sym_width(p, decls))
                        .collect::<Option<Vec<_>>>()?,
                )?;
                let n = self.expr(count);
                return Some(Sym {
                    text: format!("({n}) * ({})", inner.text),
                    depends: inner.depends || consteval::eval(count, &self.env).is_err(),
                });
            }
            ExprKind::Binary { op, lhs, rhs } => match op {
                BinOp::Mul if known == self.sum_of(lhs, rhs, decls) => (vec![&**lhs, &**rhs], true),
                BinOp::MulWrap if known.is_some() && known == self.sum_of(lhs, rhs, decls) => {
                    (vec![&**lhs, &**rhs], true)
                }
                BinOp::Shl | BinOp::Shr => (vec![&**lhs], false),
                _ => (vec![&**lhs, &**rhs], false),
            },
            ExprKind::Unary { expr: inner, .. } => (vec![&**inner], false),
            ExprKind::Call { args, .. } => (args.iter().collect(), false),
            ExprKind::IfExpr { then, els, .. } => (vec![&**then, &**els], false),
            ExprKind::Match { arms, .. } => (arms.iter().map(|a| &a.value).collect(), false),
            _ => return known.map(Sym::number),
        };
        // A comparison or a reduction is one bit whatever its operands are.
        // (A signal that is one bit only at the default is not.)
        let flag = match &expr.kind {
            ExprKind::Binary { op, .. } => matches!(
                op,
                BinOp::Eq
                    | BinOp::Ne
                    | BinOp::Lt
                    | BinOp::Le
                    | BinOp::Gt
                    | BinOp::Ge
                    | BinOp::LogicAnd
                    | BinOp::LogicOr
            ),
            ExprKind::Unary { op, .. } => !matches!(op, UnOp::Neg | UnOp::BitNot),
            ExprKind::Call { func, .. } => {
                matches!(func, Builtin::Nand | Builtin::Nor | Builtin::Xnor)
            }
            _ => false,
        };
        if flag {
            return Some(Sym::number(1));
        }
        // A constant takes its width from the other operands.
        let sized: Vec<&Expr> = operands
            .iter()
            .copied()
            .filter(|e| add || !is_constant(e, decls, &self.env))
            .collect();
        let parts = sized
            .iter()
            .map(|e| self.sym_width(e, decls))
            .collect::<Option<Vec<_>>>()?;
        if add {
            return total(parts);
        }
        // What the operator adds beyond its widest operand (a carry, a
        // constant shift), measured at the defaults.
        let widest_default = sized
            .iter()
            .filter_map(|e| infer_kind(e, decls, &self.env))
            .map(|k| k.width)
            .max();
        let mut sym = widest(parts)?;
        if let (Some(w), Some(m)) = (known, widest_default)
            && w > m
        {
            sym.text = format!("({}) + {}", sym.text, w - m);
        }
        Some(sym)
    }

    fn sum_of(&self, a: &Expr, b: &Expr, decls: &HashMap<String, Kind>) -> Option<u32> {
        Some(infer_kind(a, decls, &self.env)?.width + infer_kind(b, decls, &self.env)?.width)
    }
}
