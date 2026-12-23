//! Wire type inference: `wire sum = a + b` without the `: type`.
//!
//! The parser keeps the declared type of every signal seen so far in the
//! module (`Parser::sigs`) and works out the wire's type from its initializer
//! as a symbolic [`Type`] (widths stay expressions over the module's
//! parameters, so a parameterized module infers once, not per instance).
//!
//! This is deliberately a small, conservative subset of what the checker's own
//! typing does, covering the cases where the answer is read straight off a
//! declaration or follows a fixed width rule. The inferred type is written
//! into the AST like a written one, so the checker then checks the
//! initializer against it with its ordinary rules: if this module and the
//! checker ever disagree, the user gets an ordinary width error, never a
//! silently wrong width. Anything it cannot decide is rejected with E1117
//! and the fix is to write the type.
//!
//! Only signals declared ABOVE the wire are visible (declaration order is
//! free elsewhere, but inference needs the type first).

use crate::ast::*;
use crate::span::Span;
use std::collections::HashMap;

/// What the parser remembers about a declared name.
#[derive(Clone, Debug)]
pub(super) enum Sig {
    /// A port, wire or register of this type.
    Value(Type),
    /// A memory: the type of one element (`m[i]` reads an element).
    Mem(Type),
}

/// Why a type could not be inferred, and where.
pub(super) struct NoType {
    pub span: Span,
    pub why: String,
}

fn no<T>(span: Span, why: impl Into<String>) -> Result<T, NoType> {
    Err(NoType {
        span,
        why: why.into(),
    })
}

fn int(n: u128, span: Span) -> Expr {
    Expr {
        kind: ExprKind::Int {
            value: n.into(),
            raw: n.to_string(),
        },
        span,
    }
}

/// A literal's value when it fits 64 bits.
fn small(b: &crate::bits::Bits) -> Option<u128> {
    match b {
        crate::bits::Bits::Small(v) => Some(*v),
        crate::bits::Bits::Wide(_) => None,
    }
}

fn bin(op: BinOp, l: Expr, r: Expr) -> Expr {
    let span = l.span.join(r.span);
    // Numbers are folded: the emitter mishandles a width written as constant
    // arithmetic more than one operator deep.
    let nested = |e: &Expr| matches!(e.kind, ExprKind::Binary { .. });
    if (nested(&l) || nested(&r))
        && let (Some(x), Some(y)) = (number(&l), number(&r))
    {
        match op {
            BinOp::Add => return int((x + y) as u128, span),
            BinOp::Mul => return int((x * y) as u128, span),
            _ => {}
        }
    }
    Expr {
        kind: ExprKind::Binary {
            op,
            lhs: Box::new(l),
            rhs: Box::new(r),
        },
        span,
    }
}

/// The value of a width that names no parameter.
fn number(e: &Expr) -> Option<i128> {
    crate::value::const_eval(e, &Default::default()).ok()
}

/// The width of a scalar type as an expression.
fn width(t: &Type, span: Span) -> Option<Expr> {
    match t {
        Type::Bit => Some(int(1, span)),
        Type::Bits(w) | Type::Signed(w) => Some((**w).clone()),
        _ => None,
    }
}

/// The larger of two width expressions, when this pass can tell: both are
/// numbers, or they are written the same way.
fn wider(a: Expr, b: Expr) -> Option<Expr> {
    if let (Some(x), Some(y)) = (number(&a), number(&b)) {
        return Some(if x >= y { a } else { b });
    }
    // Otherwise the two are only known to be equal if they read the same.
    (crate::pretty::expr_str(&a) == crate::pretty::expr_str(&b)).then_some(a)
}

fn is_signed(t: &Type) -> bool {
    matches!(t, Type::Signed(_))
}

/// A scalar type of the given signedness and width.
fn scalar(signed: bool, w: Expr) -> Type {
    if signed {
        Type::Signed(Box::new(w))
    } else {
        Type::Bits(Box::new(w))
    }
}

/// The type of `e`, from the signals in `sigs`.
pub(super) fn infer(sigs: &HashMap<String, Sig>, e: &Expr) -> Result<Type, NoType> {
    let sp = e.span;
    match &e.kind {
        ExprKind::Bool(_) => Ok(Type::Bit),
        ExprKind::Int { .. } => no(
            sp,
            "a number has no width of its own, so nothing here fixes the wire's width",
        ),
        ExprKind::Ident(n) => match sigs.get(n) {
            Some(Sig::Value(t)) => Ok(t.clone()),
            Some(Sig::Mem(_)) => no(
                sp,
                format!("`{n}` is a memory; read one word with `{n}[i]`"),
            ),
            None => no(
                sp,
                format!("`{n}` is not a port, wire or register declared above this wire"),
            ),
        },
        ExprKind::Unary { op, expr } => match op {
            UnOp::BitNot => infer(sigs, expr),
            UnOp::LogicNot | UnOp::RedAnd | UnOp::RedOr | UnOp::RedXor => Ok(Type::Bit),
            UnOp::Neg => {
                let t = infer(sigs, expr)?;
                match (&t, width(&t, sp)) {
                    (Type::Signed(_), Some(w)) => {
                        Ok(Type::Signed(Box::new(bin(BinOp::Add, w, int(1, sp)))))
                    }
                    _ => no(sp, "`-` needs a `signed` operand"),
                }
            }
        },
        ExprKind::Binary { op, lhs, rhs } => infer_binary(sigs, sp, *op, lhs, rhs),
        // The branches must agree, so the first one that has a type decides;
        // the checker verifies the rest.
        ExprKind::IfExpr { then, els, .. } => infer(sigs, then).or_else(|_| infer(sigs, els)),
        ExprKind::Match { arms, .. } => {
            let mut last = None;
            for a in arms {
                match infer(sigs, &a.value) {
                    Ok(t) => return Ok(t),
                    Err(e) => last = Some(e),
                }
            }
            Err(last.unwrap_or(NoType {
                span: sp,
                why: "this `match` has no arms".into(),
            }))
        }
        ExprKind::Concat(parts) => concat_width(sigs, parts, sp).map(|w| Type::Bits(Box::new(w))),
        ExprKind::Replicate { count, parts } => {
            let w = concat_width(sigs, parts, sp)?;
            Ok(Type::Bits(Box::new(bin(BinOp::Mul, (**count).clone(), w))))
        }
        ExprKind::Index { base, .. } => {
            if let ExprKind::Ident(n) = &base.kind
                && let Some(Sig::Mem(elem)) = sigs.get(n)
            {
                return Ok(elem.clone());
            }
            match infer(sigs, base)? {
                Type::Array { elem, .. } => Ok(*elem),
                _ => Ok(Type::Bit),
            }
        }
        ExprKind::Slice { hi, lo, .. } => {
            // Only literal bounds: a width written `hi - lo + 1` would need a
            // lossless subtraction inside a type, which has no hardware form.
            match (&hi.kind, &lo.kind) {
                (ExprKind::Int { value: h, .. }, ExprKind::Int { value: l, .. }) => {
                    let (h, l) = (small(h), small(l));
                    match (h, l) {
                        (Some(h), Some(l)) if h >= l => {
                            Ok(Type::Bits(Box::new(int(h - l + 1, sp))))
                        }
                        _ => no(sp, "this slice's bounds are not a plain `hi:lo` range"),
                    }
                }
                _ => no(
                    sp,
                    "a slice has a known width only when both bounds are plain numbers",
                ),
            }
        }
        ExprKind::Call { func, args } => infer_call(sigs, sp, *func, args),
        ExprKind::Field { .. } => no(
            sp,
            "a field or instance output has a type this pass cannot see",
        ),
        ExprKind::FnCall { name, .. } => no(
            sp,
            format!("the return type of `{}` is not visible here", name.name),
        ),
        ExprKind::BundleLit(_) | ExprKind::ArrayLit(_) | ExprKind::EnumConstruct { .. } => {
            no(sp, "this value's type is named, not computed from widths")
        }
    }
}

fn concat_width(sigs: &HashMap<String, Sig>, parts: &[Expr], sp: Span) -> Result<Expr, NoType> {
    let mut total: Option<Expr> = None;
    for p in parts {
        let t = infer(sigs, p)?;
        let Some(w) = width(&t, p.span) else {
            return no(
                p.span,
                "only `bit`, `bits` and `signed` parts can be joined",
            );
        };
        total = Some(match total {
            None => w,
            Some(acc) => bin(BinOp::Add, acc, w),
        });
    }
    match total {
        Some(w) => Ok(w),
        None => no(sp, "an empty `{}` has no width"),
    }
}

fn infer_binary(
    sigs: &HashMap<String, Sig>,
    sp: Span,
    op: BinOp,
    lhs: &Expr,
    rhs: &Expr,
) -> Result<Type, NoType> {
    use BinOp::*;
    match op {
        Eq | Ne | Lt | Le | Gt | Ge | LogicAnd | LogicOr => Ok(Type::Bit),
        // Same-width operators: the type of whichever side has one (a bare
        // number on one side takes the other's).
        AddWrap | SubWrap | MulWrap | BitAnd | BitOr | BitXor => {
            infer(sigs, lhs).or_else(|_| infer(sigs, rhs))
        }
        // Lossless: `+`/`-` gain a carry bit, `*` adds the widths.
        Add | Sub | Mul => {
            let (lt, rt) = (infer(sigs, lhs)?, infer(sigs, rhs)?);
            let (Some(lw), Some(rw)) = (width(&lt, sp), width(&rt, sp)) else {
                return no(sp, "arithmetic needs `bit`, `bits` or `signed` operands");
            };
            let w = if matches!(op, Mul) {
                bin(Add, lw, rw)
            } else {
                let Some(wider) = wider(lw, rw) else {
                    return no(sp, "which operand is wider depends on a parameter");
                };
                bin(Add, wider, int(1, sp))
            };
            Ok(scalar(is_signed(&lt) && is_signed(&rt), w))
        }
        Shl | Shr => no(
            sp,
            "a shift's result width depends on its amount, which this pass does not work out",
        ),
        Coalesce => no(sp, "the type of `??` is not worked out here"),
    }
}

fn infer_call(
    sigs: &HashMap<String, Sig>,
    sp: Span,
    func: Builtin,
    args: &[Expr],
) -> Result<Type, NoType> {
    use Builtin::*;
    let first = || match args.first() {
        Some(a) => infer(sigs, a),
        None => no(sp, "this call has no argument"),
    };
    match func {
        Extend | Trunc => {
            let t = first()?;
            match args.get(1) {
                Some(n) => Ok(scalar(is_signed(&t), n.clone())),
                None => no(sp, "this call needs a width"),
            }
        }
        SignedCast | UnsignedCast => {
            let t = first()?;
            match width(&t, sp) {
                Some(w) => Ok(scalar(matches!(func, SignedCast), w)),
                None => no(sp, "a cast needs a `bit`, `bits` or `signed` operand"),
            }
        }
        Min | Max => infer(sigs, &args[0]).or_else(|_| infer(sigs, &args[1])),
        Abs => {
            let t = first()?;
            match (&t, width(&t, sp)) {
                (Type::Signed(_), Some(w)) => {
                    Ok(Type::Signed(Box::new(bin(BinOp::Add, w, int(1, sp)))))
                }
                _ => no(sp, "`abs` needs a `signed` operand"),
            }
        }
        Nand | Nor | Xnor => Ok(Type::Bit),
        _ => no(sp, "the type of this builtin is not worked out here"),
    }
}

impl super::Parser {
    /// The type of `wire name = init`, or `None` after recording E1117.
    pub(super) fn infer_wire_type(&mut self, name: &Ident, init: &Expr) -> Option<Type> {
        match infer(&self.sigs, init) {
            Ok(t) => Some(t),
            Err(NoType { span, why }) => {
                self.error(
                    span,
                    "E1117",
                    format!("cannot work out the type of wire `{}`", name.name),
                    format!(
                        "{why}; write the type: `wire {}: bits[N] = ...` (spec/02 section 1.3)",
                        name.name
                    ),
                );
                None
            }
        }
    }
}
