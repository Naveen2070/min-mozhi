//! Shared width/kind rules — Stage 4, Phase A1a.
//!
//! The checker (`checker/widths/`) and the simulator
//! (`mimz-sim`'s `sim/value.rs`) each computed expression width/
//! signedness rules independently, and independent copies of the same
//! rule can drift — BUG-21 (`docs/audit/bugs.md`) is the exact shape:
//! the simulator's slice evaluator inherited the sliced base's
//! signedness instead of always being unsigned, disagreeing with the
//! checker's own `slice_ty`. This module holds ONE implementation per
//! operator rule; both sides call into it instead of each carrying
//! their own copy.
//!
//! Every width and signedness rule for an expression lives here, and the
//! checker, emitter, simulator and IR call it (GAP-1). `width_agreement.rs`
//! compares what they answer. Outside its reach: widths written over module
//! parameters (`emit_verilog/symbolic.rs`), the model of Verilog's own sizing
//! (`emit_verilog/self_determined.rs`), and the checker's requirement that two
//! operands or branches have the same type, which is type equality.

use crate::ast::{BinOp, Builtin, Expr, ExprKind, UnOp};

/// Widths above this are rejected (checker's E0410) — keeps `2^n`
/// arithmetic trivially safe, and no real design comes close. The ONE
/// definition both the checker and `mimz-sim`'s `value::checked_width`
/// consume — previously two independent copies (checker-only), which is
/// exactly the class of drift this module exists to prevent (see the
/// module doc comment's BUG-21 story).
pub const MAX_WIDTH: i128 = 1_000_000;

/// A value's width + signedness — the minimal shape every per-operator
/// width/kind rule needs, independent of whether the caller has a
/// static type (the checker's `Ty`) or a concrete runtime value (the
/// simulator's `Val`). Deliberately does NOT model anything beyond a
/// scalar bit-vector — bundle/enum/memory/array width rules are
/// structurally different problems (field layout, variant encoding,
/// cell width) that don't fit a `(width, signed)` pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kind {
    pub width: u32,
    pub signed: bool,
}

/// Is `e` a compile-time value, one that takes its type from what is next to
/// it? Literals, names `named` calls constant, `clog2`, and any operator over
/// those except the wrapping ones, which have no width to wrap at.
pub fn is_constant(e: &Expr, named: &dyn Fn(&str) -> bool) -> bool {
    match &e.kind {
        ExprKind::Int { .. } | ExprKind::Bool(_) => true,
        ExprKind::Ident(name) => named(name),
        ExprKind::Unary { expr, .. } => is_constant(expr, named),
        ExprKind::Binary { op, lhs, rhs } => {
            !matches!(
                op,
                BinOp::AddWrap | BinOp::SubWrap | BinOp::MulWrap | BinOp::Coalesce
            ) && is_constant(lhs, named)
                && is_constant(rhs, named)
        }
        ExprKind::Call {
            func: Builtin::Clog2,
            ..
        } => true,
        _ => false,
    }
}

/// Does `e` take its type from what is next to it, as a branch? A compile-time
/// value does, and so does an `if`/`match` whose every branch does, although
/// its condition is only known at run time. So this is not [`is_constant`]:
/// such an expression cannot be folded.
pub fn adapts(e: &Expr, named: &dyn Fn(&str) -> bool) -> bool {
    match &e.kind {
        ExprKind::IfExpr { then, els, .. } => adapts(then, named) && adapts(els, named),
        ExprKind::Match { arms, .. } => arms.iter().all(|a| adapts(&a.value, named)),
        _ => is_constant(e, named),
    }
}

/// The type of an `if`/`match`, from each branch's type and whether it
/// [`adapts`]. The sized branches share one type, which the others take. When
/// every branch adapts, the result is wide enough for all of them.
pub fn branches_result(branches: impl IntoIterator<Item = (Kind, bool)>) -> Option<Kind> {
    let mut joined: Option<Kind> = None;
    for (k, adapts) in branches {
        if !adapts {
            return Some(k);
        }
        joined = Some(joined.map_or(k, |j| {
            // An unsigned value needs one more bit among signed ones.
            let signed = j.signed || k.signed;
            let own = |x: Kind| x.width + u32::from(signed && !x.signed);
            Kind {
                width: own(j).max(own(k)),
                signed,
            }
        }));
    }
    joined
}

/// The type a compile-time value takes next to a sized operand: the sibling's
/// signedness, and its width unless the value needs more. `natural` is the
/// value's own minimal width, `negative` whether that already holds a sign.
/// A matching operator also requires the value to fit, so it gets the
/// sibling's type exactly.
pub fn constant_beside(natural: u32, negative: bool, sibling: Kind) -> Kind {
    let signed = sibling.signed || negative;
    let own = natural + u32::from(signed && !negative);
    Kind {
        width: sibling.width.max(own),
        signed,
    }
}

/// The type two operands work at once a constant has taken its sibling's: the
/// wider of the two, signed if either is.
pub fn joined(a: Kind, b: Kind) -> Kind {
    Kind {
        width: a.width.max(b.width),
        signed: a.signed || b.signed,
    }
}

/// The width of `a + b`, `a - b` (`is_mul` false) or `a * b`: enough to lose
/// nothing.
pub fn lossless_width(a: u32, b: u32, is_mul: bool) -> u32 {
    if is_mul { a + b } else { a.max(b) + 1 }
}

/// The type of a unary operator's result: `-` gains the carry bit and `~`
/// keeps the operand's type; `!` and the reductions give one bit.
pub fn unary_result(op: UnOp, operand: Kind) -> Kind {
    match op {
        UnOp::Neg => Kind {
            width: operand.width + 1,
            signed: true,
        },
        UnOp::BitNot => operand,
        UnOp::LogicNot | UnOp::RedAnd | UnOp::RedOr | UnOp::RedXor => Kind {
            width: 1,
            signed: false,
        },
    }
}

/// The result of a built-in that takes one value: `x` is that value's type and
/// `target` the width written in `extend`/`trunc`. `None` for `min`/`max`,
/// which follow [`matched_result`], and for the built-ins with no value of
/// their own.
pub fn builtin_result(func: Builtin, x: Kind, target: Option<u32>) -> Option<Kind> {
    let kind = |width, signed| Some(Kind { width, signed });
    match func {
        Builtin::Extend | Builtin::Trunc => kind(target?, x.signed),
        Builtin::SignedCast => kind(x.width, true),
        Builtin::UnsignedCast | Builtin::Encoding => kind(x.width, false),
        // The extra bit holds `abs(MIN)`.
        Builtin::Abs => kind(x.width + 1, true),
        Builtin::Nand | Builtin::Nor | Builtin::Xnor => kind(1, false),
        Builtin::Min
        | Builtin::Max
        | Builtin::Clog2
        | Builtin::SyncDoubleFlop
        | Builtin::SyncPulse => None,
    }
}

/// `x[i]`: one unsigned bit, whatever `x` is.
pub const BIT_SELECT: Kind = Kind {
    width: 1,
    signed: false,
};

/// `{a, b}`: the parts' widths added. Saturates; a caller bounds it by
/// [`MAX_WIDTH`].
pub fn concat_width(parts: impl IntoIterator<Item = u128>) -> u128 {
    parts.into_iter().fold(0, u128::saturating_add)
}

/// `{N{a, b}}`: `count` copies of an `inner`-bit group, or `None` when that is
/// not a width from 1 to [`MAX_WIDTH`].
pub fn replicate_width(inner: u128, count: i128) -> Option<u32> {
    let total = u128::try_from(count).ok()?.checked_mul(inner)?;
    (1..=MAX_WIDTH as u128)
        .contains(&total)
        .then_some(total as u32)
}

/// Why a rule function rejected its inputs. No message text — each
/// caller (the checker's diagnostics, the simulator's plain `String`
/// errors) renders its own wording from these structured fields, so
/// existing error codes/text are unaffected by this refactor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleError {
    /// A shift amount was `signed` (spec/02 section 3: shift amounts are
    /// non-negative, so `signed` never makes sense there).
    ShiftAmountSigned,
    /// `[hi:lo]` written with `hi < lo` — slices are `[hi:lo]`, most
    /// significant bit first.
    SliceReversed { hi: u32, lo: u32 },
    /// `hi` is not a valid bit position of a value that's `base_width`
    /// bits wide (`hi >= base_width`).
    SliceOutOfRange { hi: u32, base_width: u32 },
    /// Two `Kind`s that were required to agree (fully, for
    /// `matched_result`; on signedness only, for `lossless_result`)
    /// didn't. Which specific mismatch this is (signedness vs. width) is
    /// for the caller to determine by comparing `a`/`b`'s own fields —
    /// no message text here, same pattern as every other variant.
    KindMismatch { a: Kind, b: Kind },
    /// `<<`'s grown width (`lhs.width + growth`) exceeds `MAX_WIDTH` —
    /// same ceiling every other width-producing rule enforces, just
    /// reached through shift growth instead of a literal or a `+`/`*`
    /// chain.
    ShiftGrowthTooWide { lhs: Kind, growth: u128 },
}

/// `<<`: BUG-30 (`docs/audit/bugs.md`) — the old rule ("keeps the LEFT
/// operand's kind, full stop") was a STATIC claim the RUNTIME value
/// didn't honor: real Verilog's `<<` is context-determined, so the same
/// `din << 2` computed a different number depending only on whether it
/// sat in an 8-bit `extend()` or a bare `bits[4]` wire — naming a
/// subexpression silently changed the answer. Fixed by adopting Chisel's
/// rule instead of chasing Verilog's: `<<` GROWS, so the declared type
/// always already bounds the true value, no context needed anywhere.
/// `const_amount` is `Some(k)` when the shift amount is a compile-time
/// constant (grows by exactly `k`); `None` for a genuine runtime signal
/// (grows by the worst case its OWN width can hold, `2^width - 1`).
///
/// `>>`: right-shifting only ever REDUCES a value's magnitude, so the
/// left operand's own width already bounds the result — `grows: false`
/// keeps the original "preserves the left operand's kind" rule, which
/// was never wrong for `>>` (BUG-30's repro only ever used `<<`).
pub fn shift_result(
    lhs: Kind,
    amount: Kind,
    const_amount: Option<u128>,
    grows: bool,
) -> Result<Kind, RuleError> {
    if amount.signed {
        return Err(RuleError::ShiftAmountSigned);
    }
    if !grows {
        return Ok(lhs);
    }
    let growth = const_amount.unwrap_or_else(|| {
        1u128
            .checked_shl(amount.width)
            .map(|p| p - 1)
            .unwrap_or(u128::MAX)
    });
    let width = (lhs.width as u128).saturating_add(growth);
    if width == 0 || width > MAX_WIDTH as u128 {
        return Err(RuleError::ShiftGrowthTooWide { lhs, growth });
    }
    Ok(Kind {
        width: width as u32,
        signed: lhs.signed,
    })
}

/// `[hi:lo]`, both bounds inclusive, `0 <= lo <= hi < base_width`.
/// Always unsigned regardless of the sliced value's own kind — this one
/// function, called from both the checker's `slice_ty` and the
/// simulator's `ExprKind::Slice` evaluation, is what makes BUG-21
/// (`docs/audit/bugs.md`) structurally impossible to reintroduce: there
/// is no second copy of this rule left to drift.
pub fn slice_result(base_width: u32, hi: u32, lo: u32) -> Result<Kind, RuleError> {
    if hi < lo {
        return Err(RuleError::SliceReversed { hi, lo });
    }
    if hi >= base_width {
        return Err(RuleError::SliceOutOfRange { hi, base_width });
    }
    Ok(Kind {
        width: hi - lo + 1,
        signed: false,
    })
}

/// `+`/`-`/`*`: lossless growth (spec/02 section 3) — the result never
/// drops information, so operand widths may differ freely; only
/// signedness must already match (the checker rejects mixing `signed`
/// and `bits` before this point — `lossless_ty`,
/// `crates/mimz-core/src/checker/widths/ops/mod.rs`). `is_mul` selects `*`'s
/// "sum of both widths" rule from `+`/`-`'s "grows by exactly one bit"
/// rule. This unification is what fixes BUG-22
/// (`docs/audit/bugs.md`): the simulator's `Sub` arm previously
/// hardcoded its result `signed: true` unconditionally, disagreeing
/// with this same rule whenever both operands were actually unsigned.
pub fn lossless_result(a: Kind, b: Kind, is_mul: bool) -> Result<Kind, RuleError> {
    if a.signed != b.signed {
        return Err(RuleError::KindMismatch { a, b });
    }
    Ok(Kind {
        width: lossless_width(a.width, b.width, is_mul),
        signed: a.signed,
    })
}

/// The width-matching family: `+%`/`-%`/`*%` (wrapping arithmetic),
/// `&`/`|`/`^` (bitwise), and the operand-compatibility check every
/// comparison operator (`==`/`!=`/`<`/`<=`/`>`/`>=`) also performs
/// before producing its own always-1-bit result. Both sides must be the
/// IDENTICAL `Kind` — same width AND same signedness, no growth, no
/// coercion. Returns that shared `Kind` (the caller discards it for
/// comparisons, which always yield `Kind { width: 1, signed: false }`
/// regardless — that constant needs no shared function, there is no
/// rule to drift).
pub fn matched_result(a: Kind, b: Kind) -> Result<Kind, RuleError> {
    if a == b {
        Ok(a)
    } else {
        Err(RuleError::KindMismatch { a, b })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shr_preserves_lhs_kind() {
        let lhs = Kind {
            width: 8,
            signed: false,
        };
        let amount = Kind {
            width: 3,
            signed: false,
        };
        assert_eq!(shift_result(lhs, amount, None, false), Ok(lhs));
    }

    #[test]
    fn shr_preserves_signed_lhs() {
        let lhs = Kind {
            width: 16,
            signed: true,
        };
        let amount = Kind {
            width: 4,
            signed: false,
        };
        assert_eq!(shift_result(lhs, amount, None, false), Ok(lhs));
    }

    #[test]
    fn shift_result_rejects_signed_amount() {
        let lhs = Kind {
            width: 8,
            signed: false,
        };
        let amount = Kind {
            width: 3,
            signed: true,
        };
        assert_eq!(
            shift_result(lhs, amount, None, false),
            Err(RuleError::ShiftAmountSigned)
        );
        assert_eq!(
            shift_result(lhs, amount, None, true),
            Err(RuleError::ShiftAmountSigned)
        );
    }

    #[test]
    fn shl_with_a_constant_amount_grows_by_exactly_that_amount() {
        // BUG-30's own repro: `din: bits[4] << 2` must be wide enough to
        // hold every possible result (up to 15 << 2 == 60, which needs 6
        // bits) — not stay at `din`'s own 4 bits.
        let lhs = Kind {
            width: 4,
            signed: false,
        };
        let amount = Kind {
            width: 2,
            signed: false,
        };
        assert_eq!(
            shift_result(lhs, amount, Some(2), true),
            Ok(Kind {
                width: 6,
                signed: false
            })
        );
    }

    #[test]
    fn shl_with_a_dynamic_amount_grows_by_the_amounts_own_worst_case() {
        // No compile-time value for the amount — it could be anything up
        // to `2^width - 1` at runtime, so growth must cover THAT worst
        // case (Chisel's own rule for a hardware shift amount).
        let lhs = Kind {
            width: 4,
            signed: false,
        };
        let amount = Kind {
            width: 3,
            signed: false,
        };
        assert_eq!(
            shift_result(lhs, amount, None, true),
            Ok(Kind {
                width: 4 + 7, // 2^3 - 1 == 7
                signed: false
            })
        );
    }

    #[test]
    fn shl_preserves_signedness_while_growing() {
        let lhs = Kind {
            width: 8,
            signed: true,
        };
        let amount = Kind {
            width: 2,
            signed: false,
        };
        assert_eq!(
            shift_result(lhs, amount, Some(3), true),
            Ok(Kind {
                width: 11,
                signed: true
            })
        );
    }

    #[test]
    fn shl_growth_past_max_width_is_an_error() {
        let lhs = Kind {
            width: 8,
            signed: false,
        };
        let amount = Kind {
            width: 8,
            signed: false,
        };
        let err = shift_result(lhs, amount, Some(MAX_WIDTH as u128), true).unwrap_err();
        assert!(matches!(err, RuleError::ShiftGrowthTooWide { .. }));
    }

    #[test]
    fn slice_result_computes_width_and_is_always_unsigned() {
        // A slice of ANYTHING is unsigned — this is the exact rule
        // BUG-21 (docs/audit/bugs.md) found the simulator getting wrong
        // by copying the sliced base's own signedness instead.
        assert_eq!(
            slice_result(9, 5, 3),
            Ok(Kind {
                width: 3,
                signed: false
            })
        );
    }

    #[test]
    fn slice_result_single_bit() {
        assert_eq!(
            slice_result(8, 4, 4),
            Ok(Kind {
                width: 1,
                signed: false
            })
        );
    }

    #[test]
    fn slice_result_rejects_reversed_bounds() {
        assert_eq!(
            slice_result(8, 2, 5),
            Err(RuleError::SliceReversed { hi: 2, lo: 5 })
        );
    }

    #[test]
    fn slice_result_rejects_out_of_range_hi() {
        assert_eq!(
            slice_result(8, 8, 0),
            Err(RuleError::SliceOutOfRange {
                hi: 8,
                base_width: 8
            })
        );
    }

    #[test]
    fn lossless_result_add_grows_by_one_bit() {
        let a = Kind {
            width: 8,
            signed: false,
        };
        let b = Kind {
            width: 6,
            signed: false,
        };
        assert_eq!(
            lossless_result(a, b, false),
            Ok(Kind {
                width: 9,
                signed: false
            })
        );
    }

    #[test]
    fn lossless_result_mul_sums_widths() {
        let a = Kind {
            width: 8,
            signed: false,
        };
        let b = Kind {
            width: 6,
            signed: false,
        };
        assert_eq!(
            lossless_result(a, b, true),
            Ok(Kind {
                width: 14,
                signed: false
            })
        );
    }

    #[test]
    fn lossless_result_preserves_signed_when_both_operands_are() {
        let a = Kind {
            width: 8,
            signed: true,
        };
        let b = Kind {
            width: 6,
            signed: true,
        };
        assert_eq!(
            lossless_result(a, b, false),
            Ok(Kind {
                width: 9,
                signed: true
            })
        );
    }

    #[test]
    fn lossless_result_rejects_mixed_signedness() {
        let a = Kind {
            width: 8,
            signed: false,
        };
        let b = Kind {
            width: 8,
            signed: true,
        };
        assert_eq!(
            lossless_result(a, b, false),
            Err(RuleError::KindMismatch { a, b })
        );
    }

    #[test]
    fn matched_result_returns_the_shared_kind() {
        let k = Kind {
            width: 8,
            signed: false,
        };
        assert_eq!(matched_result(k, k), Ok(k));
    }

    #[test]
    fn matched_result_rejects_different_widths() {
        let a = Kind {
            width: 8,
            signed: false,
        };
        let b = Kind {
            width: 6,
            signed: false,
        };
        assert_eq!(matched_result(a, b), Err(RuleError::KindMismatch { a, b }));
    }

    #[test]
    fn matched_result_rejects_different_signedness() {
        let a = Kind {
            width: 8,
            signed: false,
        };
        let b = Kind {
            width: 8,
            signed: true,
        };
        assert_eq!(matched_result(a, b), Err(RuleError::KindMismatch { a, b }));
    }

    #[test]
    fn max_width_matches_the_checkers_own_ceiling() {
        // The checker's own width-range check (`checker/widths/mod.rs`'s
        // `eval_width`) accepts `1..=MAX_WIDTH` — this constant is the
        // single source of truth both sides now consume.
        assert_eq!(MAX_WIDTH, 1_000_000);
    }
}
