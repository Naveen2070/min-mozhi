//! Shared value model + expression evaluator for the simulator.
//!
//! A [`Val`] is a 2-state bit-vector (width `1..=1_000_000`; values over
//! 128 bits take the `Bits::Wide` slow path) carrying a width and a signed
//! flag, honoring the spec's width semantics (lossless `+ - *` grow, the
//! `+% -% *%` family wraps, slices/concat/`extend`/`trunc` resize). [`eval`]
//! interprets an [`Expr`] against a [`Resolver`] — both the combinational
//! evaluator ([`super::comb`]) and `mimz-sim`'s event-driven kernel
//! (`sim::kernel`) implement `Resolver`, so the expression semantics live in
//! exactly one place.

use std::collections::{BTreeMap, HashMap};

use crate::REPEAT_BUDGET;
use crate::ast::{
    self, BinOp, Builtin, Expr, ExprKind, FnParam, FnStmt, FuncDecl, Pattern, Type, UnOp,
};

pub use crate::bits::{Bits, mask};
pub use crate::wide;

pub use crate::bits::bits_to_decimal_string;

// Re-exported crate-wide (not just `use`d here) so `ir::exec` — the IR-level
// interpreter behind Task 18's differential test — evaluates every arithmetic/
// logical cell through the SAME two functions the AST evaluator uses, instead
// of carrying a second copy of the width/overflow/X-propagation rules.
pub(crate) use binary::{binary_ctx, collect_shift_chain, unary};
use fn_eval::{call, eval_fn_call};

use crate::diag::Diag;

/// A bit-vector value: the low `width` bits of `bits` are meaningful.
/// `pub` (re-exported at `mimz_sim::sim::Val`) since
/// `EmulationHost::on_change`/`on_tick` hand this to the shell crate's
/// peripheral implementations. Not `Copy`: `Bits::Wide`'s `Vec<u64>` can't
/// be a bitwise copy, so adding wide-value support dropped `Val` to
/// `Clone`-only. Every caller that relied on
/// implicit-copy semantics gets a compiler error at the exact site
/// needing an explicit `.clone()`, rather than a silent bug.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Val {
    /// The value's bit pattern; only the low `width` bits are meaningful.
    /// MEANINGLESS when `unknown` is `true`.
    pub bits: Bits,
    /// Bit width, `1..=1_000_000` (`crate::width_rules::MAX_WIDTH`).
    pub width: u32,
    /// Whether `bits` is interpreted as two's-complement `signed`.
    pub signed: bool,
    /// Coarse whole-value taint: `true` means the value is X-state (e.g. an
    /// uninitialized register/wire before its driving logic has settled)
    /// and `bits` must not be trusted. Propagates through most operators —
    /// see the `.unknown` checks scattered through `eval`/`binary.rs`.
    pub unknown: bool,
}

impl Val {
    /// Builds a `Small`-path `Val`, masking `bits` to `width` (`width`
    /// floors at 1). Every caller with `width <= 128` gets this same
    /// `Small`-backed shape; only values wide enough to need `Bits::Wide`
    /// go through `new_wide` instead.
    pub fn new(bits: u128, width: u32, signed: bool) -> Val {
        Val {
            bits: Bits::Small(bits & mask(width)),
            width: width.max(1),
            signed,
            unknown: false,
        }
    }
    /// Builds a `Val` from a limb vector, masking to `width` and
    /// auto-narrowing to `Bits::Small` when `width <= 128` — so
    /// `width <= 128` implies `Small` is an invariant every OTHER
    /// constructor/consumer can rely on without re-checking. `limbs`
    /// must have exactly `wide::limb_count(width)` elements.
    pub fn new_wide(mut limbs: Vec<u64>, width: u32, signed: bool) -> Val {
        wide::mask_to_width(&mut limbs, width);
        if width <= 128 {
            let lo = limbs.first().copied().unwrap_or(0) as u128;
            let hi = limbs.get(1).copied().unwrap_or(0) as u128;
            return Val::new(lo | (hi << 64), width, signed);
        }
        Val {
            bits: Bits::Wide(limbs),
            width,
            signed,
            unknown: false,
        }
    }
    /// An unconstrained value of the given width/signedness.
    pub fn unknown(width: u32, signed: bool) -> Val {
        Val {
            bits: Bits::Small(0),
            width: width.max(1),
            signed,
            unknown: true,
        }
    }
    /// A compile-time integer used as a value: minimal width that holds
    /// it. For an `i128`-ranged value (loop/repeat counters — always
    /// small in practice, bounded by their own sanity limits) — always
    /// `Small`. A source LITERAL (which may be arbitrary-width, BUG-13
    /// layer 2) goes through `from_literal` instead.
    pub fn from_int(v: i128) -> Val {
        if v >= 0 {
            let w = (128 - (v as u128).leading_zeros()).max(1);
            Val::new(v as u128, w, false)
        } else {
            let w = (129 - v.leading_ones()).max(1);
            Val::new(v as u128, w, true)
        }
    }
    /// A source integer literal (`ExprKind::Int`'s `Bits`) used as a
    /// runtime value: minimal width that holds it, same convention as
    /// `from_int`'s non-negative branch (a literal is always non-negative
    /// — the lexer never produces a negative `Bits`) but not capped at
    /// 128 bits (BUG-13 layer 2) — `new_wide` auto-narrows to `Small`
    /// when the natural width still fits.
    pub fn from_literal(value: &crate::bits::Bits) -> Val {
        let width = crate::bits::natural_width(value).max(1);
        let limbs = crate::bits::to_limbs(value, width);
        Val::new_wide(limbs, width, false)
    }
    /// A NEGATED source integer literal (`-9`), given its magnitude.
    ///
    /// BUG-43 (`docs/audit/bugs.md`): `-n` is a **constant**, not `Neg`
    /// applied to an n-bit value. Evaluating it as the latter negated
    /// inside `from_literal`'s unsigned `natural_width(n)` bits — which
    /// cannot hold `-n` — so `-9` wrapped to `+7` and `-1` to `+1`, and
    /// the resulting small POSITIVE value then zero-extended into
    /// whatever signed slot it landed in. The emitter renders `(-9)` and
    /// lets Verilog size it from context, so the two disagreed for every
    /// `-n` whose magnitude does not already fill its destination width.
    ///
    /// One extra bit is exactly what a two's-complement negation needs
    /// (`natural_width(9) == 4`, and `-9` needs 5), matching
    /// [`Val::from_int`]'s own `129 - leading_ones` rule — but computed
    /// over `Bits`, so an arbitrarily-wide literal (BUG-13 layer 2,
    /// beyond `i128`) is served too, which `from_int` cannot do.
    ///
    /// Signed, so the assignment/comparison that consumes it
    /// sign-extends rather than zero-extends. Widening to the
    /// destination stays the consumer's job, exactly as for
    /// `from_literal`.
    pub fn negated_literal(value: &crate::bits::Bits) -> Val {
        // Saturating at MAX_WIDTH rather than growing past it: a literal
        // already at the width ceiling has nowhere to put the sign bit,
        // and negating in place there is strictly better than panicking
        // on a width the checker would have rejected anyway.
        let width = crate::bits::natural_width(value)
            .max(1)
            .saturating_add(1)
            .min(crate::width_rules::MAX_WIDTH as u32);
        let limbs = crate::bits::to_limbs(value, width);
        Val::new_wide(wide::neg(&limbs, width), width, true)
    }
    /// `true` if this value is on the wide (>128-bit) slow path.
    pub fn is_wide(&self) -> bool {
        matches!(self.bits, Bits::Wide(_))
    }
    /// This value's limbs, promoting a `Small` value to a
    /// `wide::limb_count(self.width)`-length vector on the fly. Used by
    /// every wide-path operator (Task 6) to treat both operands
    /// uniformly regardless of which one is actually wide.
    pub fn to_limbs(&self) -> Vec<u64> {
        match &self.bits {
            Bits::Wide(v) => v.clone(),
            Bits::Small(b) => {
                let mut out = wide::zeros(self.width);
                out[0] = *b as u64;
                if out.len() > 1 {
                    out[1] = (*b >> 64) as u64;
                }
                out
            }
        }
    }
    /// Sign-aware value, sign-extended to i128 for signed comparisons.
    /// PANICS on ANY `Wide` value (an `unreachable!` guard fires regardless
    /// of its width) — every caller of this function operates on values
    /// already known to be `Small` (the narrow fast path only; Task 6's
    /// wide dispatch never calls this).
    pub fn as_i128(&self) -> i128 {
        let Bits::Small(bits) = &self.bits else {
            unreachable!("as_i128 called on a Wide value — narrow-path-only helper")
        };
        let m = mask(self.width);
        let b = bits & m;
        if self.signed && self.width >= 1 && (b >> (self.width - 1)) & 1 == 1 {
            (b | !m) as i128
        } else {
            b as i128
        }
    }
    /// The meaningful bits (masked to `width`) as a `u128` — PANICS on a
    /// `Wide` value (same "narrow-path-only" contract as `as_i128`;
    /// display code goes through `wide::to_decimal_string`/
    /// `to_binary_string` instead, see Task 11).
    pub fn masked(&self) -> u128 {
        let Bits::Small(bits) = &self.bits else {
            unreachable!("masked() called on a Wide value — narrow-path-only helper")
        };
        bits & mask(self.width)
    }
    /// This value's bits, masked to `width`, as a `Bits` — the
    /// `Bits`-returning counterpart to `masked()`/`as_i128()` for
    /// callers (like `Sim::peek`/`Sim::snapshot`) that must handle BOTH
    /// `Small` and `Wide` values, not just the narrow fast path.
    pub fn bits_masked(&self) -> Bits {
        match &self.bits {
            Bits::Small(b) => Bits::Small(b & mask(self.width)),
            Bits::Wide(limbs) => {
                let mut out = limbs.clone();
                wide::mask_to_width(&mut out, self.width);
                Bits::Wide(out)
            }
        }
    }
    /// The value's least significant bit — works for both `Small` and
    /// `Wide` without the caller needing to branch.
    pub fn lsb(&self) -> u128 {
        match &self.bits {
            Bits::Small(b) => b & 1,
            Bits::Wide(limbs) => wide::bit_at(limbs, 0) as u128,
        }
    }
    /// This value's low 128 bits as a `u128`, for contexts (like a shift
    /// AMOUNT) that only ever care about small magnitudes regardless of
    /// the operand's declared width. A `Wide` value too large to matter
    /// here (shifting by more than 2^128) saturates to `u128::MAX`, which
    /// every caller already treats as "shift the whole value away."
    pub fn bits_small_or_zero(&self) -> u128 {
        match &self.bits {
            Bits::Small(b) => *b,
            Bits::Wide(limbs) => {
                if wide::cmp_unsigned(limbs, &wide::from_u128(u128::MAX, self.width))
                    == std::cmp::Ordering::Greater
                {
                    u128::MAX
                } else {
                    (limbs.first().copied().unwrap_or(0) as u128)
                        | ((limbs.get(1).copied().unwrap_or(0) as u128) << 64)
                }
            }
        }
    }
}

/// Thin re-export of `wide::from_u128` — `mimz-sim`'s `kernel.rs` goes
/// through `value`'s own surface rather than reaching into `wide` directly,
/// so it stays `pub` (not `pub(super)`) even though `kernel.rs` now reaches
/// it across the crate boundary via `sim::value`'s re-export of
/// `mimz_core::value`.
pub fn wide_limbs_from_u128(v: u128, width: u32) -> Vec<u64> {
    wide::from_u128(v, width)
}

/// Build a `Val` from a raw `u128` bit pattern at `width`, zero-extending
/// into `Bits::Wide` when `width > 128` instead of defaulting to `Small`
/// like `Val::new` does. `Val::new` is deliberately narrow-only (its own
/// doc comment: "every caller with `width <= 128`") — it is UNSAFE to call
/// it with a `width` that isn't already known to be `<= 128`, because it
/// unconditionally builds `Bits::Small`, silently violating the
/// `width <= 128 ⟹ Small` invariant every dispatch in this file (and every
/// consumer of `Val::is_wide()`) relies on. This is the width-aware
/// counterpart for any construction site whose `width` is a SIGNAL's own
/// declared width (which may be runtime-supplied and arbitrarily large),
/// as opposed to a small literal constant (`1`, `8`, ...) a caller already
/// knows is narrow. Mirrors `Sim::set`'s existing `Small`-vs-`Wide` match.
pub fn from_u128_at_width(v: u128, width: u32, signed: bool) -> Val {
    if width <= 128 {
        Val::new(v, width, signed)
    } else {
        Val::new_wide(wide::from_u128(v, width), width, signed)
    }
}

/// Build a `Val` from a compile-time-folded constant (`ConstVal`), sign/
/// zero-extending its own natural width to the signal's declared `width`.
/// The width-aware counterpart of `from_u128_at_width` for constants that
/// may already be wider than `u128` (BUG-13 layer 2) — `Reg.reset`/
/// `Mem.init` are `ConstVal` now, not `i128`.
pub fn from_const_at_width(
    cv: &crate::checker::consteval::ConstVal,
    width: u32,
    signed: bool,
) -> Val {
    let limbs = wide::extend(
        &crate::bits::to_limbs(&cv.bits, cv.width),
        cv.width,
        width,
        cv.signed,
    );
    Val::new_wide(limbs, width, signed)
}

/// Fit `v`'s bit pattern into width `w`, tagging the result `signed`.
///
/// Truncates when `w <= v.width`. When `w > v.width` the fill depends on
/// the SOURCE's own signedness: sign-extend a signed `v`, zero-pad an
/// unsigned one — the same rule `wide::extend` implements and the same
/// one Verilog applies when a value reaches a wider context.
///
/// BUG-43 (`docs/audit/bugs.md`): this used to zero-pad unconditionally,
/// documented as "a pure reinterpret, NOT a sign-extending resize". That
/// was harmless while the only sub-width values reaching it were
/// unsigned literals — but a negative literal is a narrow SIGNED value
/// (`Val::negated_literal`), and zero-padding it dropped the sign, so
/// `-1` in a `signed[8]` wire read back as 3 instead of 255 while the
/// emitted Verilog said 255.
///
/// Single definition on purpose: `comb.rs` and `kernel.rs` each carried
/// a byte-identical private copy of the old zero-padding version, and
/// `value.rs` a third — three copies of one resize rule is the same
/// drift surface [`GAP-1`](../../../../../docs/audit/gaps.md) describes, and
/// fixing one copy would have left the other two wrong.
pub fn resize_to_width(v: Val, w: u32, signed: bool) -> Val {
    if w <= v.width {
        let mut limbs = v.to_limbs();
        limbs.resize(wide::limb_count(w), 0);
        return Val::new_wide(limbs, w, signed);
    }
    Val::new_wide(wide::extend(&v.to_limbs(), v.width, w, v.signed), w, signed)
}

/// [`crate::width_rules::adapts`] with this resolver's constants.
fn adapts<R: Resolver>(r: &R, e: &Expr) -> bool {
    crate::width_rules::adapts(e, &|name| r.is_constant(name))
}

/// [`crate::width_rules::is_constant`] with this resolver's constants.
fn is_constant<R: Resolver>(r: &R, e: &Expr) -> bool {
    crate::width_rules::is_constant(e, &|name| r.is_constant(name))
}

/// BUG-107: next to a `bits` or `signed` operand, a constant takes that
/// operand's signedness and at least its width, as the checker types it and
/// Verilog computes it. `v` is what `e` evaluated to.
fn adapt_constant<R: Resolver>(r: &R, e: &Expr, v: Val, sibling: &Val) -> Val {
    if !is_constant(r, e) {
        return v;
    }
    let sibling = crate::width_rules::Kind {
        width: sibling.width,
        signed: sibling.signed,
    };
    let k = crate::width_rules::constant_beside(v.width, v.signed, sibling);
    resize_to_width(v, k.width, k.signed)
}

/// Both operands of an operator whose sides share one type, with a constant
/// side adapted to the other.
fn operands<R: Resolver>(r: &mut R, lhs: &Expr, rhs: &Expr) -> Result<(Val, Val), Box<Diag>> {
    let a = eval(r, lhs)?;
    let b = eval(r, rhs)?;
    Ok(match (is_constant(r, lhs), is_constant(r, rhs)) {
        (true, false) => (adapt_constant(r, lhs, a, &b), b),
        (false, true) => {
            let b = adapt_constant(r, rhs, b, &a);
            (a, b)
        }
        _ => (a, b),
    })
}

/// The value of a constant `e`, computed exactly (a negative result is signed,
/// so it sign-extends into a wider slot). `None` leaves `e` to the ordinary
/// evaluator, which reports the error.
fn fold_constant<R: Resolver>(r: &R, e: &Expr) -> Option<Val> {
    if !is_constant(r, e) {
        return None;
    }
    let cv = crate::checker::consteval::eval(e, &build_env(r.ints())).ok()?;
    let v = cv.to_i128_saturating();
    Some(if v < 0 {
        Val::from_int(v)
    } else {
        Val::from_literal(&cv.bits)
    })
}

/// BUG-77: an integer literal evaluates at its minimal natural width, but the
/// checker types an `if`/`match` as ALL its branches unified, so a literal
/// that wins against a wider sibling must be widened to that sibling's width
/// before an enclosing `~`, `-`, concat or index sees it (the way Verilog and
/// `ir::lower` size it). Only a bare literal needs this; any other branch
/// already carries its declared width. A sibling that cannot be evaluated
/// (it names an enum payload binding, say) is ignored.
fn widen_to_siblings<'e, R: Resolver>(
    r: &mut R,
    taken: Val,
    taken_expr: &Expr,
    siblings: impl Iterator<Item = &'e Expr>,
) -> Val {
    if !adapts(r, taken_expr) {
        return taken;
    }
    let kind = |v: &Val| crate::width_rules::Kind {
        width: v.width,
        signed: v.signed,
    };
    let mut kinds = vec![(kind(&taken), true)];
    for sibling in siblings {
        if let Ok(v) = eval(r, sibling) {
            kinds.push((kind(&v), adapts(r, sibling)));
        }
    }
    let crate::width_rules::Kind { width, signed } =
        crate::width_rules::branches_result(kinds).unwrap_or_else(|| kind(&taken));
    if width > taken.width || signed != taken.signed {
        resize_to_width(taken, width, signed)
    } else {
        taken
    }
}

/// Resolves names while an expression is evaluated: a signal/reg/wire to its
/// current value, plus the compile-time integer environment for index and
/// slice bounds. The two evaluators differ only in `signal`. `pub` (not just
/// `pub(super)`) since `mimz-core`'s `width_rules_conformance` integration
/// test (Stage 4 T3) implements this trait to drive `eval` from outside
/// `mimz-sim` entirely.
pub trait Resolver {
    /// Resolve `name` to a value — a signal (evaluating its driver if
    /// combinational) or a compile-time constant. Errors if `name` is neither.
    fn signal(&mut self, name: &str) -> Result<Val, String>;
    /// The compile-time integer environment (params + consts).
    fn ints(&self) -> &BTreeMap<String, i128>;
    /// Is `name` a compile-time constant here, rather than a signal or local?
    fn is_constant(&self, name: &str) -> bool {
        self.ints().contains_key(name)
    }
    /// Is `name` a memory? Distinguishes `m[addr]` (a runtime-addressed memory
    /// read returning the element) from `s[i]` (a constant-indexed bit select).
    /// Resolvers without memory state (the combinational-only evaluator) say no.
    fn is_mem(&self, _name: &str) -> bool {
        false
    }
    /// Read cell `addr` of memory `name`. Returns the cell's current value (or
    /// the memory's init value for a never-written / out-of-range cell).
    fn mem_read(&mut self, name: &str, _addr: u128) -> Result<Val, String> {
        Err(format!("memory `{name}` is not available in this context"))
    }
    /// The user-defined function table — `None` in contexts that have no access
    /// to the parsed function declarations (e.g. a bare test without elaboration).
    fn funcs(&self) -> Option<&HashMap<String, FuncDecl>> {
        None
    }
    /// If `name` is an array in scope (a `fn` param or `let` binding), its
    /// element count — so `name[i]` resolves against the synthesized `name_i`
    /// scalars. Resolvers with no array scope (module signals) say `None`.
    fn array_len(&self, _name: &str) -> Option<u32> {
        None
    }
}

/// Evaluate `e` against `r`. Every position is self-determined now — `<<`
/// GROWS instead of threading an enclosing target width in (BUG-30,
/// `docs/audit/bugs.md`, superseding BUG-11's context-threading fix: the
/// declared type already bounds the true value, so no ambient width needs
/// to reach a shift from an assignment target, `extend`'s argument, or a
/// branch). `pub` since `mimz-core`'s `width_rules_conformance` test
/// (Stage 4 T3) drives this directly to check the simulator's own
/// evaluator against the shared `width_rules::shift_result` and the
/// checker's `Ty`-level inference.
pub fn eval<R: Resolver>(r: &mut R, e: &Expr) -> Result<Val, Box<Diag>> {
    match &e.kind {
        ExprKind::Int { value, .. } => Ok(Val::from_literal(value)),
        ExprKind::Bool(b) => Ok(Val::new(*b as u128, 1, false)),
        ExprKind::Ident(n) => r
            .signal(n)
            .map_err(|msg| crate::diag::diag_from_bridged(e.span, msg, "S0201")),
        // BUG-43 (docs/audit/bugs.md): `-<literal>` is a CONSTANT, folded
        // here, not `Neg` applied to the magnitude's own unsigned
        // `natural_width` bits — which cannot hold the result, so `-9`
        // wrapped to `+7`. Matched on shape before the general `Unary`
        // arm below, so a negated literal never reaches `unary` at all.
        // Also covers `elaborate::int_expr`'s reconstruction of a
        // negative flattened const, which builds this exact
        // `Neg(Int(magnitude))` shape.
        ExprKind::Unary {
            op: UnOp::Neg,
            expr,
        } if matches!(expr.kind, ExprKind::Int { .. }) => {
            let ExprKind::Int { value, .. } = &expr.kind else {
                unreachable!("guarded by the `matches!` above")
            };
            Ok(Val::negated_literal(value))
        }
        // `0 - 1` is the constant -1, as the emitted Verilog and the IR
        // compute it: evaluated bit by bit at the literals' own widths it
        // wrapped to 3.
        ExprKind::Unary { .. } | ExprKind::Binary { .. } if fold_constant(r, e).is_some() => {
            Ok(fold_constant(r, e).expect("just checked"))
        }
        ExprKind::Unary { op, expr } => Ok(unary(*op, eval(r, expr)?)),
        // BUG-34 (docs/audit/bugs.md): a fused `Shl`/`Shr` chain must be
        // evaluated as one unit (`binary::eval_shift_chain`), not per-node
        // — see that function's doc comment for why. This also covers a
        // LONE shift (chain-of-one), so `shl`/`shr` are never reached from
        // here directly; they stay as directly-callable primitives for
        // callers (and tests) that already have both operands as `Val`s.
        ExprKind::Binary {
            op: BinOp::Shl | BinOp::Shr,
            ..
        } => binary::eval_shift_chain(r, e),
        // Before the operands: an optional port is only `y_valid` and
        // `y_data` here, so reading `y` would fail first (BUG-140).
        ExprKind::Binary {
            op: BinOp::Coalesce,
            ..
        } => Err(binary::unlowered_coalesce(e.span)),
        ExprKind::Binary { op, lhs, rhs } => {
            let (l, rr) = if matches!(op, BinOp::LogicAnd | BinOp::LogicOr) {
                (eval(r, lhs)?, eval(r, rhs)?)
            } else {
                operands(r, lhs, rhs)?
            };
            binary_ctx(*op, l, rr, None, e.span)
        }
        ExprKind::IfExpr { cond, then, els } => {
            let (taken, other) = if eval(r, cond)?.lsb() == 1 {
                (then, els)
            } else {
                (els, then)
            };
            let v = eval(r, taken)?;
            Ok(widen_to_siblings(r, v, taken, std::iter::once(&**other)))
        }
        ExprKind::Match { scrutinee, arms } => {
            let s = eval(r, scrutinee)?;
            for arm in arms {
                for p in &arm.patterns {
                    if pattern_matches(p, &s) {
                        let v = eval(r, &arm.value)?;
                        let others = arms
                            .iter()
                            .filter(|a| !std::ptr::eq(*a, arm))
                            .map(|a| &a.value);
                        return Ok(widen_to_siblings(r, v, &arm.value, others));
                    }
                }
            }
            Err(Box::new(
                Diag::new(
                    e.span,
                    "no `match` arm matched the value (enum patterns are not evaluated yet)",
                )
                .with_code("S0202"),
            ))
        }
        ExprKind::Concat(parts) => {
            let vals: Vec<Val> = parts.iter().map(|p| eval(r, p)).collect::<Result<_, _>>()?;
            let total = crate::width_rules::concat_width(vals.iter().map(|v| u128::from(v.width)));
            if total > crate::width_rules::MAX_WIDTH as u128 {
                return Err(Box::new(
                    Diag::new(
                        e.span,
                        format!(
                            "concatenation exceeds {} bits",
                            crate::width_rules::MAX_WIDTH
                        ),
                    )
                    .with_code("S0203"),
                ));
            }
            let total = total as u32;
            if vals.iter().any(|v| v.unknown) {
                return Ok(Val::unknown(total, false));
            }
            let mut limbs = wide::zeros(total);
            let mut shift = total;
            for v in &vals {
                shift -= v.width;
                let placed = wide::shl(
                    &wide::extend(&v.to_limbs(), v.width, total, false),
                    shift,
                    total,
                );
                limbs = wide::bitor(&limbs, &placed);
            }
            Ok(Val::new_wide(limbs, total, false))
        }
        ExprKind::Replicate { count, parts } => {
            let n = const_eval(count, r.ints())?;
            if n < 1 {
                return Err(Box::new(
                    Diag::new(count.span, "replication count must be at least 1")
                        .with_code("S0204"),
                ));
            }
            let vals: Vec<Val> = parts.iter().map(|p| eval(r, p)).collect::<Result<_, _>>()?;
            let inner = crate::width_rules::concat_width(vals.iter().map(|v| u128::from(v.width)));
            let total = crate::width_rules::replicate_width(inner, n).ok_or_else(|| {
                Box::new(
                    Diag::new(
                        e.span,
                        format!("replication exceeds {} bits", crate::width_rules::MAX_WIDTH),
                    )
                    .with_code("S0203"),
                )
            })?;
            if vals.iter().any(|v| v.unknown) {
                return Ok(Val::unknown(total, false));
            }
            let inner = inner as u32;
            // Assemble the inner group once (widest part first), then repeat it.
            let mut chunk = wide::zeros(inner);
            let mut shift = inner;
            for v in &vals {
                shift -= v.width;
                let placed = wide::shl(
                    &wide::extend(&v.to_limbs(), v.width, inner, false),
                    shift,
                    inner,
                );
                chunk = wide::bitor(&chunk, &placed);
            }
            let mut limbs = wide::zeros(total);
            for i in 0..n {
                let shift = inner * (n - 1 - i) as u32;
                let placed = wide::shl(&wide::extend(&chunk, inner, total, false), shift, total);
                limbs = wide::bitor(&limbs, &placed);
            }
            Ok(Val::new_wide(limbs, total, false))
        }
        ExprKind::Index { base, index } => {
            // An array element `vals[i]` (array-typed param or `let`) resolves
            // to the synthesized scalar `vals_i` — a constant index folds to
            // the right name, a runtime index picks it out of the element Vec
            // (plain Rust indexing; no mux needed, unlike the Verilog emitter).
            // A memory read `m[addr]` resolves the address at RUNTIME and
            // returns the whole element; a bit-vector `s[i]` selects one bit
            // at a compile-time index.
            if let ExprKind::Ident(name) = &base.kind {
                if let Some(len) = r.array_len(name) {
                    let elems: Vec<Val> = (0..len)
                        .map(|i| {
                            r.signal(&format!("{name}_{i}"))
                                .map_err(|msg| crate::diag::diag_from_bridged(e.span, msg, "S0201"))
                        })
                        .collect::<Result<_, _>>()?;
                    // A zero-length array is rejected by the checker (E0412)
                    // in the normal compiler pipeline, but this evaluator is
                    // also exercised directly on unchecked ASTs (fuzzing) —
                    // `elems.len() - 1` below would underflow, so this must
                    // be a clean `Err`, not a panic.
                    let Some(last) = elems.len().checked_sub(1) else {
                        return Err(Box::new(
                            Diag::new(e.span, format!("array `{name}` has no elements to index"))
                                .with_code("S0205"),
                        ));
                    };
                    // Out-of-range runtime index clamps to the last element,
                    // matching the emitter's ternary-chain default fallback and
                    // spec/02 §1.14 (keeps sim and Verilog in agreement).
                    let i = (eval(r, index)?.bits_small_or_zero() as usize).min(last);
                    return Ok(elems[i].clone());
                }
                if r.is_mem(name) {
                    let addr = eval(r, index)?;
                    return r
                        .mem_read(name, addr.bits_small_or_zero())
                        .map_err(|msg| crate::diag::diag_from_bridged(e.span, msg, "S0206"));
                }
            }
            let b = eval(r, base)?;
            if b.unknown {
                return Ok(Val::unknown(1, false));
            }
            let i = match const_eval(index, r.ints()) {
                Ok(n) => checked_index(n, b.width, "bit index", index.span)?,
                // A runtime index past the top bit reads 0 (spec/02 section 1.8).
                Err(_) => {
                    let n = eval(r, index)?;
                    if n.unknown {
                        return Ok(Val::unknown(1, false));
                    }
                    let n = n.bits_small_or_zero();
                    if n >= u128::from(b.width) {
                        return Ok(Val::new(0, 1, false));
                    }
                    n as u32
                }
            };
            let bit = if b.is_wide() {
                wide::bit_at(&b.to_limbs(), i) as u128
            } else {
                (b.masked() >> i) & 1
            };
            Ok(Val::new(bit, 1, false))
        }
        ExprKind::Slice { base, hi, lo } => {
            let b = eval(r, base)?;
            let hi_v = checked_index(
                const_eval(hi, r.ints())?,
                b.width,
                "slice high bound",
                hi.span,
            )?;
            let lo_v = checked_index(
                const_eval(lo, r.ints())?,
                b.width,
                "slice low bound",
                lo.span,
            )?;
            // A slice is always unsigned regardless of the base's own
            // kind (BUG-21, docs/audit/bugs.md) — enforced by
            // `width_rules::slice_result`, the same function the
            // checker's own `slice_ty` calls, so there is exactly one
            // copy of this rule left. `checked_index` above already
            // guarantees `hi`/`lo` are each individually in range, so
            // only the reversed-bounds case can actually fire here.
            let k = crate::width_rules::slice_result(b.width, hi_v, lo_v).map_err(|_| {
                Box::new(
                    Diag::new(
                        hi.span.join(lo.span),
                        "slice bounds reversed (write `[hi:lo]`, msb first)",
                    )
                    .with_code("S0208"),
                )
            })?;
            let lo = lo_v;
            if b.unknown {
                return Ok(Val::unknown(k.width, false));
            }
            if !b.is_wide() {
                Ok(Val::new((b.masked() >> lo) & mask(k.width), k.width, false))
            } else {
                let mut shifted = wide::shr(&b.to_limbs(), lo);
                shifted.resize(wide::limb_count(k.width), 0);
                Ok(Val::new_wide(shifted, k.width, false))
            }
        }
        ExprKind::Field { .. } => Err(Box::new(
            Diag::new(
                e.span,
                "enum-variant / instance-port access is not supported by the evaluator yet",
            )
            .with_code("S0209"),
        )),
        ExprKind::Call { func, args } => call(r, *func, args),
        ExprKind::FnCall { name, args } => eval_fn_call(r, name, args),
        ExprKind::BundleLit(_) => Err(Box::new(
            Diag::new(
                e.span,
                "BundleLit reached value evaluator — should be pre-expanded by elaborate",
            )
            .with_code("S0210"),
        )),
        ExprKind::ArrayLit(_) => Err(Box::new(
            Diag::new(
                e.span,
                "array literal is only valid as a `fn` argument or `let` binding \
                 (both pre-expand to scalars before evaluation)",
            )
            .with_code("S0211"),
        )),
        ExprKind::EnumConstruct { .. } => Err(Box::new(
            Diag::new(
                e.span,
                "EnumConstruct reached value evaluator — should be pre-expanded by elaborate",
            )
            .with_code("S0212"),
        )),
    }
}

pub(super) fn pattern_matches(p: &Pattern, s: &Val) -> bool {
    // Helper: extract the low 128 bits of s without the saturation that
    // bits_small_or_zero() applies to values > u128::MAX.
    let low128 = |s: &Val| -> u128 {
        match &s.bits {
            Bits::Small(b) => *b,
            Bits::Wide(limbs) => {
                (limbs.first().copied().unwrap_or(0) as u128)
                    | ((limbs.get(1).copied().unwrap_or(0) as u128) << 64)
            }
        }
    };
    match p {
        Pattern::Wildcard => true,
        Pattern::Int { value, .. } => {
            // Same low-128-bits extraction as `low128(s)` above, for the
            // pattern literal's own (possibly wide, BUG-13 layer 2) `Bits`.
            let vlow = match value {
                Bits::Small(b) => *b,
                Bits::Wide(limbs) => {
                    (limbs.first().copied().unwrap_or(0) as u128)
                        | ((limbs.get(1).copied().unwrap_or(0) as u128) << 64)
                }
            };
            low128(s) & mask(s.width.min(128)) == vlow & mask(s.width.min(128))
        }
        Pattern::IntMask {
            value,
            mask: m,
            shift,
            ..
        } => {
            let bits = if *shift == 0 {
                low128(s)
            } else {
                let limbs = crate::bits::to_limbs(&s.bits, s.width);
                (0..128)
                    .filter(|i| {
                        let at = (i + shift) as usize;
                        limbs
                            .get(at / 64)
                            .is_some_and(|l| (l >> (at % 64)) & 1 == 1)
                    })
                    .fold(0, |acc, i| acc | (1u128 << i))
            };
            (bits & *m) == (*value & *m)
        }
        Pattern::Bool(b) => s.lsb() == (*b as u128),
        // BUG-40 (docs/audit/bugs.md): true ONLY on the clocked path
        // (`elaborate/rewrite.rs`, which always lowers a `Pattern::Variant`
        // to `IntMask` first, after validating the enum name is real).
        // `comb::eval_outputs` — the standalone combinational-only
        // evaluator the fuzz harness and `differential()`
        // (tests/self_determined_regression.rs) call directly, deliberately
        // bypassing the checker — has no such lowering pass, so a
        // syntactically-legal `EnumName.variant` pattern referencing a name
        // that isn't a real enum (the parser never checks that; only the
        // checker does) can reach here unlowered. Never match rather than
        // panic — the sibling S0202 "no match arm matched" error already
        // anticipates exactly this ("enum patterns are not evaluated yet").
        Pattern::Variant { .. } => false,
    }
}

/// The declared (width, signed) of a hardware type, evaluating any width
/// expression in the const environment. `span` is the declaring signal/
/// field/param's own span — `ast::Type` itself carries none.
pub fn type_width(
    ty: &Type,
    ints: &BTreeMap<String, i128>,
    span: crate::span::Span,
) -> Result<(u32, bool), Box<Diag>> {
    match ty {
        Type::Bit => Ok((1, false)),
        Type::Bits(e) => Ok((checked_width(const_eval(e, ints)?, e.span)?, false)),
        Type::Signed(e) => Ok((checked_width(const_eval(e, ints)?, e.span)?, true)),
        Type::Named(n) => Err(Box::new(
            Diag::new(
                span,
                format!(
                    "signal of enum type `{}` — the simulator does not model enum signals yet",
                    n.name.name
                ),
            )
            .with_code("S0213"),
        )),
        Type::Bundle { .. } => Err(Box::new(
            Diag::new(
                span,
                "Type::Bundle reached type_width — should be pre-flattened by elaborate",
            )
            .with_code("S0214"),
        )),
        // An array type never reaches here: an array param/`let` is expanded to
        // per-element scalars (each queried via its ELEMENT type), array module
        // signals are rejected (E0416), and array bundle/enum-payload fields are
        // rejected/flattened. Mirror the Bundle arm rather than panicking.
        Type::Array { .. } => Err(Box::new(
            Diag::new(
                span,
                "Type::Array reached type_width — arrays expand to per-element scalars",
            )
            .with_code("S0215"),
        )),
    }
}

pub(super) fn checked_width(n: i128, span: crate::span::Span) -> Result<u32, Box<Diag>> {
    use crate::width_rules::MAX_WIDTH;
    if n < 1 {
        Err(Box::new(
            Diag::new(span, format!("width must be at least 1, got {n}")).with_code("S0216"),
        ))
    } else if n > MAX_WIDTH {
        Err(Box::new(
            Diag::new(
                span,
                format!("width {n} exceeds the maximum of {MAX_WIDTH} bits"),
            )
            .with_code("S0217"),
        ))
    } else {
        Ok(n as u32)
    }
}

/// Build the checker's `Env` (name -> `ConstVal`) from this file's own
/// folded-`i128` `consts`/`params` map, via `ConstVal::from_i128`. Shared by
/// `const_eval` and `const_eval_wide` below.
fn build_env(ints: &BTreeMap<String, i128>) -> crate::checker::consteval::Env {
    ints.iter()
        .map(|(k, v)| {
            (
                k.clone(),
                crate::checker::consteval::ConstVal::from_i128(*v),
            )
        })
        .collect()
}

/// Compile-time const evaluation for widths, parameters, consts, indices, and
/// slice bounds. **Delegates to the checker's hardened evaluator**
/// (`checker::consteval::eval`) — the single source of truth — which uses
/// `checked_*` arithmetic and guarded shifts, so an oversized const such as
/// `1 << 200` is a clean error, never a debug panic or a silent release wrap.
///
/// Narrows the checker's arbitrary-width `ConstVal` result back to `i128`
/// via `to_i128_saturating` — every caller here wants a STRUCTURAL size
/// (a width, depth, index, or repeat bound), never a `Reg.reset`/`Mem.init`
/// DATA value, and those are already capped far below `i128::MAX` by their
/// own sanity limits (`MAX_WIDTH`, `MAX_DEPTH`), so this narrowing is exact
/// in every legal design (BUG-13 layer 2's arbitrary-width representation
/// only actually matters for `const_eval_wide`, below).
pub fn const_eval(e: &Expr, ints: &BTreeMap<String, i128>) -> Result<i128, Box<Diag>> {
    crate::checker::consteval::eval(e, &build_env(ints))
        .map(|v| v.to_i128_saturating())
        .map_err(Box::new)
}

/// Compile-time const evaluation for a `Reg.reset`/`Mem.init` expression —
/// the one place a compile-time value's own MAGNITUDE (not just a
/// structural size) matters, so this returns the checker's own
/// arbitrary-width `ConstVal` directly instead of narrowing it to `i128`
/// (BUG-13 layer 2).
pub fn const_eval_wide(
    e: &Expr,
    ints: &BTreeMap<String, i128>,
) -> Result<crate::checker::consteval::ConstVal, Box<Diag>> {
    crate::checker::consteval::eval(e, &build_env(ints)).map_err(Box::new)
}

/// The value of a `reg` reset or `mem` init, which the checker has already
/// limited to constants (BUG-118). [`const_eval_wide`] folds plain arithmetic;
/// a concatenation, `extend`, a `fn` call or an enum payload needs the value
/// evaluator (BUG-119).
pub fn constant_value(
    e: &Expr,
    ints: &BTreeMap<String, i128>,
    funcs: &HashMap<String, FuncDecl>,
) -> Result<crate::checker::consteval::ConstVal, Box<Diag>> {
    const_eval_wide(e, ints).or_else(|folding_error| {
        let mut r = Constants { ints, funcs };
        let v = eval(&mut r, e).map_err(|_| folding_error)?;
        let bits = crate::bits::from_limbs(v.to_limbs(), v.width);
        let negative = v.signed && crate::bits::top_bit_set(&bits, v.width);
        let (bits, width, signed) = crate::bits::shrink(&bits, v.width, negative);
        Ok(crate::checker::consteval::ConstVal {
            bits,
            width,
            signed,
        })
    })
}

/// A [`Resolver`] that knows only compile-time constants and functions.
struct Constants<'a> {
    ints: &'a BTreeMap<String, i128>,
    funcs: &'a HashMap<String, FuncDecl>,
}

impl Resolver for Constants<'_> {
    fn signal(&mut self, name: &str) -> Result<Val, String> {
        match self.ints.get(name) {
            Some(v) => Ok(Val::from_int(*v)),
            None => Err(format!("`{name}` is not a constant")),
        }
    }
    fn ints(&self) -> &BTreeMap<String, i128> {
        self.ints
    }
    fn funcs(&self) -> Option<&HashMap<String, FuncDecl>> {
        Some(self.funcs)
    }
}

/// A bit index or slice bound must be a non-negative integer inside the value's
/// width. Rejects negative / out-of-range positions instead of truncating via
/// `as u32` or a later oversized shift (`>> n`, `n >= 128`, which panics).
pub fn checked_index(
    n: i128,
    width: u32,
    what: &str,
    span: crate::span::Span,
) -> Result<u32, Box<Diag>> {
    if (0..width as i128).contains(&n) {
        Ok(n as u32)
    } else {
        Err(Box::new(
            Diag::new(
                span,
                format!("{what} {n} is out of range for a {width}-bit value"),
            )
            .with_code("S0207"),
        ))
    }
}

/// Pick `module` from `file`, or the file's only module when `None`. No
/// span in scope precise enough to beat `Span::default()` — `want` is a
/// bare `&str` and an absent/ambiguous module has no single declaration to
/// point at (mirrors `elaborate_project_with_mode`'s own defensive
/// zero-span "no files" case).
pub fn pick_module<'a>(
    file: &'a ast::File,
    want: Option<&str>,
) -> Result<&'a ast::Module, Box<Diag>> {
    let mods: Vec<&ast::Module> = file
        .items
        .iter()
        .filter_map(|i| match i {
            ast::TopItem::Module(m) => Some(m),
            _ => None,
        })
        .collect();
    match want {
        Some(n) => mods
            .iter()
            .copied()
            .find(|m| m.name.name == n)
            .ok_or_else(|| {
                Box::new(
                    Diag::new(
                        crate::span::Span::default(),
                        format!("no module named `{n}` in this file"),
                    )
                    .with_code("S0218"),
                )
            }),
        None => match mods.as_slice() {
            [one] => Ok(one),
            [] => Err(Box::new(
                Diag::new(crate::span::Span::default(), "file defines no module")
                    .with_code("S0219"),
            )),
            many => Err(Box::new(
                Diag::new(
                    crate::span::Span::default(),
                    format!(
                        "file defines {} modules — choose one with --module <name>",
                        many.len()
                    ),
                )
                .with_code("S0220"),
            )),
        },
    }
}

mod binary;
mod fn_eval;

#[cfg(test)]
mod tests;
