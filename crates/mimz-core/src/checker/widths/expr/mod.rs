//! The bidirectional typing engine: `check_expr` pushes an expected type
//! down (so `if`/`match` arms are checked individually and literals get
//! the fit check), `infer_ty` synthesizes bottom-up. Lvalue/index/slice
//! typing (the same range rules serve both sides of an assignment) is
//! in the `lvalue` sibling.

mod lvalue;

use crate::ast::{BinOp, Expr, ExprKind, LValue};
use crate::span::Span;

use super::super::Checker;
use super::super::consteval;
use super::super::names::Bind;
use super::{
    BundleShapeMatch, Ty, Wcx, bits, fits_in_count, max_signed_v, max_unsigned, min_signed, same,
    show,
};

impl<'a> Checker<'a> {
    /// Check `e` against a context-provided type. The expected type is
    /// pushed INTO `if`/`match` arms (so each arm is checked, not the
    /// unified whole) and into compile-time integers (the fit check).
    pub(super) fn check_expr(&mut self, cx: &mut Wcx<'a>, e: &'a Expr, expected: Ty<'a>) {
        if matches!(expected, Ty::Unknown) {
            let _ = self.infer_ty(cx, e); // still surface inner errors
            return;
        }
        match &e.kind {
            ExprKind::IfExpr { cond, then, els } => {
                self.check_cond(cx, cond);
                let live = Self::const_branch(cx, cond);
                let slots = Self::hide_slots_if(cx, live == Some(false));
                self.check_expr(cx, then, expected.clone());
                Self::restore_slots(cx, slots);
                let slots = Self::hide_slots_if(cx, live == Some(true));
                self.check_expr(cx, els, expected);
                Self::restore_slots(cx, slots);
            }
            ExprKind::Match { scrutinee, arms } => {
                let st = self.infer_ty(cx, scrutinee);
                self.check_patterns(cx, scrutinee.span, st.clone(), arms);
                let en_decl = if let Ty::Enum(en) = st {
                    Some(en)
                } else {
                    None
                };
                for arm in arms {
                    let injected = if let Some(en) = en_decl {
                        self.inject_arm_bindings(cx, en, &arm.patterns)
                    } else {
                        Vec::new()
                    };
                    self.check_expr(cx, &arm.value, expected.clone());
                    for (name, prev) in injected {
                        match prev {
                            Some(old_ty) => {
                                cx.sigs.insert(name, old_ty);
                            }
                            None => {
                                cx.sigs.remove(name.as_str());
                            }
                        }
                    }
                }
            }
            ExprKind::BundleLit(inits) => {
                if let Ty::Bundle {
                    name,
                    bfile_hint,
                    args,
                } = expected
                {
                    self.check_bundle_lit(cx, name, bfile_hint, args, inits, e.span);
                } else {
                    // Bundle literal where a bundle wasn't expected — recurse
                    // for inner errors, same as infer_ty's own BundleLit arm.
                    for init in inits {
                        let _ = self.infer_ty(cx, &init.value);
                    }
                }
            }
            // `??` needs the context type: a bare-literal fallback (`x ?? 0`)
            // adapts to the LHS's `data` width, and the surrounding target
            // type is what distinguishes a clean unwrap from an E0912
            // mismatch (see `coalesce_ty`). The generic `_` arm below infers
            // bottom-up with no context, so `??` gets its own arm here.
            ExprKind::Binary {
                op: BinOp::Coalesce,
                lhs,
                rhs,
            } => {
                let lt = self.infer_ty(cx, lhs);
                let rt = self.infer_ty(cx, rhs);
                let got = self.coalesce_ty(cx, (lhs, lt), (rhs, rt), expected.clone());
                self.expect_ty(cx, e, got, expected);
            }
            _ => {
                let got = self.infer_ty(cx, e);
                self.expect_ty(cx, e, got, expected);
            }
        }
    }

    /// `got` must match `expected` (compile-time ints get the fit check).
    fn expect_ty(&mut self, cx: &mut Wcx<'a>, e: &'a Expr, got: Ty<'a>, expected: Ty<'a>) {
        match (got, expected) {
            (Ty::Unknown, _) | (_, Ty::Unknown) => {}
            (Ty::CtInt(v), t) => self.fit(cx, e.span, &v, t),
            (g, t) if same(&g, &t) => {}
            (g @ Ty::Bundle { .. }, t @ Ty::Bundle { .. }) => {
                match self.bundle_shape_match(cx, t, g, e.span) {
                    BundleShapeMatch::Compatible => {}
                    BundleShapeMatch::MissingField(field) => {
                        self.err(
                            cx.file,
                            e.span,
                            "E0910",
                            format!(
                                "the provided bundle is missing field `{field}`, which the \
                                 expected bundle type requires"
                            ),
                            "structural matching allows extra fields on the provided bundle, \
                             but never fewer — add the missing field, or use a bundle that \
                             already has it",
                        );
                    }
                    BundleShapeMatch::FieldTypeMismatch {
                        field,
                        expected,
                        got,
                    } => {
                        self.err(
                            cx.file,
                            e.span,
                            "E0907",
                            format!("field `{field}`: expected {expected}, got {got}"),
                            "widths/types must match exactly — nothing resizes implicitly at \
                             a bundle field boundary",
                        );
                    }
                }
            }
            (g, t) => {
                // The classic dropped-carry moment: `value + 1` into a
                // same-width target. Teach `+%` (spec/02 section 1.2).
                let grew_by_one = matches!(
                    (&g, &t),
                    (Ty::Bits(gw), Ty::Bits(tw)) if *gw == tw + 1
                ) || matches!((&g, &t), (Ty::Bits(2), Ty::Bit));
                let is_add_sub = matches!(
                    &e.kind,
                    ExprKind::Binary {
                        op: BinOp::Add | BinOp::Sub,
                        ..
                    }
                );
                // BUG-30 (docs/audit/bugs.md): `<<` grows just like
                // `+`/`-`, and hitting the generic "widths must match"
                // text here — with no mention of WHY a shift's width
                // changed — was the diagnostic-side half of the same gap
                // the guide's own `<<` section had (round 2 asked for
                // both, only the guide half had landed).
                let is_shift_left = matches!(&e.kind, ExprKind::Binary { op: BinOp::Shl, .. });
                let help = if is_add_sub && grew_by_one {
                    "`+`/`-` are lossless — the result grows one bit so the \
                     carry is never dropped. For same-width wrap-around use \
                     `+%`/`-%`; to keep the carry, widen the target by one bit \
                     (spec/02 section 1.2)"
                        .to_string()
                } else if is_shift_left {
                    "`<<` is lossless too — a constant shift amount grows the \
                     result by exactly that amount, a runtime amount by its \
                     own worst case (2^N - 1), so no bit the shift produces \
                     is ever silently dropped. Widen the target to match, or \
                     wrap in `trunc(x, N)` to intentionally discard the high \
                     bits (spec/02 section 1.8); `>>` does not grow — only \
                     `<<` does"
                        .to_string()
                } else {
                    format!(
                        "widths must match exactly — nothing resizes implicitly. \
                         `extend(x, N)` widens, `trunc(x, N)` or a slice narrows \
                         (spec/02 section 1.8); the target here is {}",
                        show(&t)
                    )
                };
                self.err_args(
                    cx.file,
                    e.span,
                    "E0401",
                    format!("expected {}, found {}", show(&t), show(&g)),
                    help,
                    vec![("expected", show(&t)), ("found", show(&g))],
                );
            }
        }
    }

    /// A compile-time integer meeting a sized context: does it fit?
    pub(super) fn fit(&mut self, cx: &mut Wcx<'a>, span: Span, v: &consteval::ConstVal, t: Ty<'a>) {
        match t {
            Ty::Bit | Ty::Bits(_) => {
                let n = if let Ty::Bits(n) = t { n } else { 1 };
                if v.signed {
                    self.err(
                        cx.file,
                        span,
                        "E0405",
                        format!("`{v}` is negative, but the context is unsigned"),
                        "negative values need a `signed[N]` context \
                         (spec/02 section 1.7)",
                    );
                } else if v.width as u128 > n {
                    self.err(
                        cx.file,
                        span,
                        "E0405",
                        format!("`{v}` does not fit in {} bits", n),
                        format!(
                            "{} bits hold 0..={} — widen the target or shrink the \
                             value (a literal never wraps silently)",
                            n,
                            max_unsigned(n)
                        ),
                    );
                }
            }
            Ty::Signed(n) => {
                // A signed[n] context holds a `signed`-width-n-or-fewer
                // value; an unsigned ConstVal fits if it has ROOM for an
                // implicit sign bit (width < n), a negative ConstVal fits
                // if its own tight two's-complement width is <= n.
                let sibling = crate::width_rules::Kind {
                    width: n as u32,
                    signed: true,
                };
                if crate::width_rules::constant_beside(v.width, v.signed, sibling).width > n as u32
                {
                    self.err(
                        cx.file,
                        span,
                        "E0405",
                        format!("`{v}` does not fit in `signed[{n}]`"),
                        format!(
                            "`signed[{n}]` holds {}..={}",
                            min_signed(n),
                            max_signed_v(n)
                        ),
                    );
                }
            }
            Ty::Enum(en) => self.err(
                cx.file,
                span,
                "E0403",
                format!("a number is not a value of enum `{}`", en.name.name),
                format!(
                    "write a variant instead: `{}.{}`",
                    en.name.name,
                    en.variants
                        .first()
                        .map(|v| v.name.name.as_str())
                        .unwrap_or("...")
                ),
            ),
            Ty::Clock | Ty::Reset => self.err(
                cx.file,
                span,
                "E0403",
                format!("a number cannot drive {}", show(&t)),
                "clocks and resets come from the parent module, never from data",
            ),
            Ty::Memory { .. } => self.err(
                cx.file,
                span,
                "E0403",
                format!("a number cannot stand for {}", show(&t)),
                "address one cell — `m[addr]` — to read or write a value",
            ),
            Ty::Array { .. } => self.err(
                cx.file,
                span,
                "E0403",
                format!("a number cannot stand for {}", show(&t)),
                "index one element — `arr[idx]` — to read or write a value",
            ),
            Ty::Bundle { .. } => self.err(
                cx.file,
                span,
                "E0403",
                format!("a number cannot stand for {}", show(&t)),
                "write a bundle literal — `{ field: value, ... }` — to build a value",
            ),
            Ty::CtInt(_) | Ty::Unknown => {}
        }
    }

    /// `if`/`match`/`&&` conditions must be a single bit.
    pub(super) fn check_cond(&mut self, cx: &mut Wcx<'a>, e: &'a Expr) {
        let t = self.infer_ty(cx, e);
        match t {
            Ty::Bit | Ty::Unknown => {}
            Ty::CtInt(v) if v.is_zero() || v.is_one() => {}
            other => self.err(
                cx.file,
                e.span,
                "E0404",
                format!("a condition must be a single `bit`, found {}", show(&other)),
                "compare to make a bit (`x != 0`, `x == y`) or reduce a vector \
                 (`|x` is 1 when any bit is set)",
            ),
        }
    }

    /// Synthesize an expression's type bottom-up.
    pub(super) fn infer_ty(&mut self, cx: &mut Wcx<'a>, e: &'a Expr) -> Ty<'a> {
        match &e.kind {
            ExprKind::Int { value, .. } => {
                let w = crate::bits::natural_width(value);
                if w > crate::width_rules::MAX_WIDTH as u32 {
                    self.err(
                        cx.file,
                        e.span,
                        "E0405",
                        "literal is too large",
                        format!(
                            "values up to {} bits are supported",
                            crate::width_rules::MAX_WIDTH
                        ),
                    );
                    Ty::Unknown
                } else {
                    // `retag`, not `.clone()` — the lexer's `Bits::Wide`
                    // vector may hold more limbs than `w` needs (e.g. a
                    // hex literal with leading zero digits).
                    Ty::CtInt(consteval::ConstVal {
                        bits: crate::bits::retag(value, w),
                        width: w,
                        signed: false,
                    })
                }
            }
            ExprKind::Bool(_) => Ty::Bit,
            ExprKind::Ident(name) => self.ident_ty(cx, e.span, name),
            ExprKind::Field { base, field } => self.field_ty(cx, base, field),
            ExprKind::Unary { op, expr } => self.unary_ty(cx, e, *op, expr),
            ExprKind::Binary { op, lhs, rhs } => self.binary_ty(cx, e, *op, lhs, rhs),
            ExprKind::IfExpr { cond, then, els } => {
                self.check_cond(cx, cond);
                let live = Self::const_branch(cx, cond);
                let slots = Self::hide_slots_if(cx, live == Some(false));
                let tt = self.infer_ty(cx, then);
                Self::restore_slots(cx, slots);
                let slots = Self::hide_slots_if(cx, live == Some(true));
                let et = self.infer_ty(cx, els);
                Self::restore_slots(cx, slots);
                self.unify_arms(cx, e.span, &[(then.span, tt), (els.span, et)])
            }
            ExprKind::Match { scrutinee, arms } => {
                let st = self.infer_ty(cx, scrutinee);
                self.check_patterns(cx, scrutinee.span, st.clone(), arms);
                let en_decl = if let Ty::Enum(en) = st {
                    Some(en)
                } else {
                    None
                };
                let mut arm_tys = Vec::with_capacity(arms.len());
                for arm in arms {
                    let injected = if let Some(en) = en_decl {
                        self.inject_arm_bindings(cx, en, &arm.patterns)
                    } else {
                        Vec::new()
                    };
                    arm_tys.push((arm.value.span, self.infer_ty(cx, &arm.value)));
                    for (name, prev) in injected {
                        match prev {
                            Some(old_ty) => {
                                cx.sigs.insert(name, old_ty);
                            }
                            None => {
                                cx.sigs.remove(name.as_str());
                            }
                        }
                    }
                }
                self.unify_arms(cx, e.span, &arm_tys)
            }
            ExprKind::Concat(parts) => self.concat_ty(cx, parts),
            ExprKind::Replicate { count, parts } => self.replicate_ty(cx, count, parts),
            ExprKind::Index { base, index } => {
                let bt = self.infer_ty(cx, base);
                // A memory read `m[addr]` yields the element type (the address
                // may be a runtime signal); a bit-vector index yields one bit.
                if let Ty::Memory {
                    width,
                    signed,
                    depth,
                } = bt
                {
                    self.mem_addr_in_range(cx, index, depth);
                    return if signed {
                        Ty::Signed(width)
                    } else {
                        bits(width)
                    };
                }
                // `arr[idx]` on an array-typed base yields the element type —
                // mirrors the `Memory` case exactly (one addressable value,
                // N elements of one scalar type), but the range check speaks
                // of array length rather than memory depth (E0415 not E0406).
                if let Ty::Array {
                    elem_width,
                    elem_signed,
                    len,
                } = bt
                {
                    // BUG-57 (docs/audit/bugs.md): a freshly-constructed
                    // array literal indexed IN PLACE (`[a,a,a][0]`) has no
                    // named binding for the emitter to optimize away — it
                    // was never actually implemented end-to-end, and this
                    // arm's own `Ty::Array` match can't tell that base
                    // apart from a legitimate named array (a `fn` param),
                    // so the checker accepted it and `emit_verilog/expr.rs`
                    // PANICKED (`unreachable!("Task 8 or Task 9 wires this
                    // up")`) instead. Reject at the source instead of
                    // implementing the emitter side — this shape appears
                    // nowhere in `examples/`/`showcase/`, and `spec/02`
                    // does not promise it.
                    if matches!(base.kind, ExprKind::ArrayLit(_)) {
                        self.err(
                            cx.file,
                            base.span,
                            "E0419",
                            "an array literal cannot be indexed directly".to_string(),
                            "bind it to a `let`/`fn` parameter first, then index that name",
                        );
                        return Ty::Unknown;
                    }
                    // A constant index out of range is E0415 (mirrors mem's
                    // E0406 for an out-of-range compile-time memory address);
                    // a runtime index is allowed unchecked, same allowance
                    // mem's own read side already has for a runtime address.
                    if let Ty::CtInt(v) = self.infer_ty(cx, index)
                        && (v.is_negative() || v.to_i128_saturating() as u128 >= len)
                    {
                        self.err(
                            cx.file,
                            index.span,
                            "E0415",
                            format!("index `{v}` is out of range"),
                            format!(
                                "the array has {len} elements, so indices run 0..={}",
                                len - 1
                            ),
                        );
                        return Ty::Unknown;
                    }
                    return if elem_signed {
                        Ty::Signed(elem_width)
                    } else {
                        bits(elem_width)
                    };
                }
                let n = match bt {
                    Ty::Bit => 1,
                    Ty::Bits(n) | Ty::Signed(n) => n,
                    Ty::Unknown => return Ty::Unknown,
                    other => {
                        self.err(
                            cx.file,
                            base.span,
                            "E0406",
                            format!("{} cannot be indexed", show(&other)),
                            "only `bits[N]` / `signed[N]` values have addressable bits",
                        );
                        return Ty::Unknown;
                    }
                };
                self.index_in_range(cx, index, n);
                Ty::Bit
            }
            ExprKind::Slice { base, hi, lo } => {
                let bt = self.infer_ty(cx, base);
                let n = match bt {
                    Ty::Bit => 1,
                    Ty::Bits(n) | Ty::Signed(n) => n,
                    Ty::Unknown => return Ty::Unknown,
                    other => {
                        self.err(
                            cx.file,
                            base.span,
                            "E0406",
                            format!("{} cannot be sliced", show(&other)),
                            "only `bits[N]` / `signed[N]` values have addressable bits",
                        );
                        return Ty::Unknown;
                    }
                };
                // Slicing yields raw bits even from `signed` (decision).
                self.slice_ty(cx, hi, lo, n).unwrap_or(Ty::Unknown)
            }
            ExprKind::BundleLit(inits) => {
                // Field-by-field type check happens at the drive/wire site where the
                // bundle context (LHS type) is available. Here we just recurse into
                // field values to surface any inner errors (E0401, etc.).
                for init in inits {
                    let _ = self.infer_ty(cx, &init.value);
                }
                Ty::Unknown // bundle literals have no single scalar Ty
            }
            ExprKind::Call { func, args } => self.call_ty(cx, e, *func, args),
            ExprKind::FnCall { name, args } => {
                // Arity was checked in an earlier pass (E0803/E1110); unknown
                // callee here means a prior pass already reported the error.
                let (ffile, func) = match self.funcs.get(&name.name).copied() {
                    Some(x) => x,
                    None => {
                        for a in args {
                            let _ = self.infer_ty(cx, a);
                        }
                        return Ty::Unknown;
                    }
                };
                // Check each arg width against the corresponding param type.
                // Uses check_expr (→ expect_ty), mirroring the connection-width
                // check in check_inst_widths (widths/insts.rs) which uses
                // infer_ty + fit + same for the same "got vs expected" logic.
                for (arg, param) in args.iter().zip(func.params.iter()) {
                    let param_ty = self.fn_type_for_file(ffile, &param.ty);
                    // An array literal argument is still-polymorphic (its
                    // elements are `CtInt`s not yet fixed to a width, exactly
                    // like a bare scalar literal), so it gets a dedicated
                    // length check here (E0413) instead of the generic
                    // check_expr/expect_ty/same() path: the literal's own
                    // internal consistency (E0411/E0412/E0414) is already
                    // covered by its own `infer_ty` (the `ExprKind::ArrayLit`
                    // arm above), so only the length needs comparing against
                    // this parameter's declared length. Any OTHER kind of
                    // array-typed argument (e.g. forwarding another
                    // function's array parameter by name) falls through to
                    // `check_expr` below, which now compares array shape
                    // structurally via `same()` (widths/mod.rs).
                    if let (
                        Ty::Array {
                            elem_width,
                            elem_signed,
                            len: expected,
                        },
                        ExprKind::ArrayLit(elems),
                    ) = (&param_ty, &arg.kind)
                    {
                        let (elem_width, elem_signed, expected) =
                            (*elem_width, *elem_signed, *expected);
                        self.infer_ty(cx, arg);
                        let actual = elems.len() as u128;
                        if actual != expected {
                            self.err(
                                cx.file,
                                arg.span,
                                "E0413",
                                format!(
                                    "this array has {actual} element(s), but `{}` expects \
                                     {expected}",
                                    param.name.name
                                ),
                                "an array argument's length must exactly match the \
                                 parameter's declared length",
                            );
                        }
                        // Each literal element's own fit against the param's
                        // declared elem type (e.g. `f([300, 1, 1, 1])` into a
                        // `bits[8][4]` param) — the length check above only
                        // compares element *count*. `self.infer_ty(cx, arg)`
                        // above already walked every element once for the
                        // array literal's OWN internal consistency (E0411/
                        // E0412/E0414), so this matches on the raw `Int`
                        // literal directly (via `fit`) instead of re-running
                        // `infer_ty`/`check_expr` on each element, which would
                        // double-report any inner error a non-literal element
                        // has.
                        let elem_ty = if elem_signed {
                            Ty::Signed(elem_width)
                        } else {
                            bits(elem_width)
                        };
                        for el in elems {
                            if let ExprKind::Int { value, .. } = &el.kind {
                                let w = crate::bits::natural_width(value);
                                if w <= crate::width_rules::MAX_WIDTH as u32 {
                                    let cv = consteval::ConstVal {
                                        bits: crate::bits::retag(value, w),
                                        width: w,
                                        signed: false,
                                    };
                                    self.fit(cx, el.span, &cv, elem_ty.clone());
                                }
                            }
                        }
                        continue;
                    }
                    self.check_expr(cx, arg, param_ty);
                }
                // The call's type is the function's declared return type.
                self.fn_type_for_file(ffile, &func.ret)
            }
            ExprKind::ArrayLit(elems) => {
                if elems.is_empty() {
                    self.err(
                        cx.file,
                        e.span,
                        "E0412",
                        "`0` is not a valid array length".to_string(),
                        "an array literal needs at least one element",
                    );
                    return Ty::Unknown;
                }
                let first_ty = self.infer_ty(cx, &elems[0]);
                let (elem_width, elem_signed) = match first_ty {
                    Ty::Bit => (1, false),
                    Ty::Bits(n) => (n, false),
                    Ty::Signed(n) => (n, true),
                    // `ConstVal` already carries its own minimal width and
                    // sign — no separate min_bits/min_signed_bits needed.
                    Ty::CtInt(v) => (v.width as u128, v.signed),
                    Ty::Unknown => return Ty::Unknown,
                    other => {
                        self.err(
                            cx.file,
                            elems[0].span,
                            "E0411",
                            format!("{} cannot be an array element", show(&other)),
                            "array elements are `bit`, `bits[N]`, or `signed[N]`",
                        );
                        return Ty::Unknown;
                    }
                };
                for el in &elems[1..] {
                    let t = self.infer_ty(cx, el);
                    let matches = match t {
                        Ty::Bit => elem_width == 1 && !elem_signed,
                        Ty::Bits(n) => n == elem_width && !elem_signed,
                        Ty::Signed(n) => n == elem_width && elem_signed,
                        Ty::CtInt(_) | Ty::Unknown => true, // polymorphic / already-reported
                        _ => false,
                    };
                    if !matches {
                        self.err(
                            cx.file,
                            el.span,
                            "E0414",
                            format!(
                                "array literal elements must share one type — this element is \
                                 {}, but an earlier element fixed the array's element type",
                                show(&t)
                            ),
                            "every element of an array literal must be the same width and \
                             signedness",
                        );
                        return Ty::Unknown;
                    }
                }
                Ty::Array {
                    elem_width,
                    elem_signed,
                    len: elems.len() as u128,
                }
            }
            ExprKind::EnumConstruct {
                enum_name,
                variant,
                args,
            } => {
                let Some(edecl) = self.lookup_enum(&cx.sc, &enum_name.name) else {
                    // Unknown enum — pass 6 (names.rs) already reported it.
                    for a in args {
                        let _ = self.infer_ty(cx, a);
                    }
                    return Ty::Unknown;
                };
                let Some(decl_v) = edecl.variants.iter().find(|v| v.name.name == variant.name)
                else {
                    // Unknown variant — pass 6 already reported E0103.
                    for a in args {
                        let _ = self.infer_ty(cx, a);
                    }
                    return Ty::Unknown;
                };
                if decl_v.fields.len() != args.len() {
                    // Arity mismatch — pass 6 already reported E0806. Still
                    // infer each arg's own type so inner errors surface.
                    for a in args {
                        let _ = self.infer_ty(cx, a);
                    }
                    return Ty::Unknown;
                }
                // The enum may be declared in a different file than the
                // construction site — a field type like `bits[W]` must
                // resolve against the enum's OWN file-level consts.
                let enum_file = self
                    .enums
                    .get(&enum_name.name)
                    .and_then(|v| v.first())
                    .map(|&(f, _)| f)
                    .unwrap_or(cx.file);
                for (arg, field) in args.iter().zip(decl_v.fields.iter()) {
                    let field_ty = self.fn_type_for_file(enum_file, &field.ty);
                    self.check_expr(cx, arg, field_ty);
                }
                Ty::Enum(edecl)
            }
        }
    }

    /// What a bare name means as a VALUE in this module.
    fn ident_ty(&mut self, cx: &mut Wcx<'a>, span: Span, name: &str) -> Ty<'a> {
        if let Some(t) = cx.sigs.get(name) {
            return t.clone();
        }
        if let Some(v) = cx.env.get(name) {
            return Ty::CtInt(v.clone());
        }
        match cx.sc.names.get(name) {
            Some(Bind::Inst(_)) => {
                self.err(
                    cx.file,
                    span,
                    "E0403",
                    format!("`{name}` is an instance, not a value"),
                    format!("read one of its outputs instead: `{name}.port`"),
                );
                Ty::Unknown
            }
            Some(Bind::Enum(en)) => {
                self.err(
                    cx.file,
                    span,
                    "E0403",
                    format!("`{name}` is an enum TYPE, not a value"),
                    format!(
                        "pick a variant: `{name}.{}`",
                        en.variants
                            .first()
                            .map(|v| v.name.name.as_str())
                            .unwrap_or("...")
                    ),
                );
                Ty::Unknown
            }
            // Param/Const whose value failed to evaluate (reported), or a
            // name pass 6 already flagged as unknown (E0101).
            _ => Ty::Unknown,
        }
    }

    /// `Some(true)` when `cond` folds to a nonzero constant (only the `then`
    /// branch is live), `Some(false)` when it folds to zero, `None` otherwise.
    fn const_branch(cx: &Wcx<'a>, cond: &Expr) -> Option<bool> {
        consteval::eval(cond, &cx.env).ok().map(|v| !v.is_zero())
    }

    /// A branch a constant condition never takes (`if i == 0 { cin } else
    /// { fa[i - 1].cout }`) may name an instance slot that does not exist; it
    /// is dead, so hide the slot table (BUG-78's E0415) while checking it.
    fn hide_slots_if(cx: &mut Wcx<'a>, dead: bool) -> Option<super::InstSlots> {
        dead.then(|| std::mem::take(&mut cx.inst_slots))
    }

    fn restore_slots(cx: &mut Wcx<'a>, slots: Option<super::InstSlots>) {
        if let Some(s) = slots {
            cx.inst_slots = s;
        }
    }

    /// `base.field` — enum variant, instance output, or bundle field (mirrors pass 6's
    /// resolution; here we only need the TYPE).
    fn field_ty(
        &mut self,
        cx: &mut Wcx<'a>,
        base: &'a Expr,
        field: &'a crate::ast::Ident,
    ) -> Ty<'a> {
        let core = match &base.kind {
            ExprKind::Index { base: b, .. } if matches!(b.kind, ExprKind::Ident(_)) => b,
            _ => base,
        };
        let ExprKind::Ident(name) = &core.kind else {
            return Ty::Unknown; // E0105 already reported
        };
        // `cx.sc.names` is only ever populated for module bodies —
        // `check_func_body_widths` gives each `fn` an empty `Scope` and
        // seeds `cx.sigs` directly instead. So an entry here means `name`
        // is a module port/wire/reg/param/mem/clock/reset; its absence
        // means we're in a fn body and `name` is a genuine fn parameter.
        let sc = std::rc::Rc::clone(&cx.sc);
        if let Some(bind) = sc.names.get(name) {
            match bind {
                Bind::Inst(inst) => {
                    // BUG-78: `s[i - 1].y` at `i == 0` names an instance that
                    // was never declared. A constant index outside the slots the
                    // array declares is E0415 (as for an array); a runtime index
                    // is left alone, like every other array read.
                    // A parameter can be overridden, and Verilog cannot pick an
                    // instance by one, so `mimz compile` refuses it too.
                    if let ExprKind::Index { index, .. } = &base.kind
                        && Self::refs_param(index, cx)
                    {
                        self.err(
                            cx.file,
                            index.span,
                            "E0415",
                            format!("an index into instance array `{name}` cannot use a parameter"),
                            "index it with literals, `const` values or the `repeat` variable",
                        );
                        return Ty::Unknown;
                    }
                    if let ExprKind::Index { index, .. } = &base.kind
                        && let Ty::CtInt(v) = self.infer_ty(cx, index)
                        && let Some(Some(slots)) = cx.inst_slots.get(name)
                        && !slots.contains(&v.to_i128_saturating())
                    {
                        self.err(
                            cx.file,
                            index.span,
                            "E0415",
                            format!("instance `{name}[{v}]` does not exist"),
                            "the array declares only the indices its `repeat` produces",
                        );
                        return Ty::Unknown;
                    }
                    return self.inst_output_ty(cx, inst, field);
                }
                Bind::In | Bind::Out | Bind::Wire | Bind::Reg => {
                    // Possible bundle field access — check if this signal is
                    // bundle-typed (unchanged from before this task's Param
                    // change: this arm only ever covered In/Out/Wire/Reg).
                    if let Some(Ty::Bundle {
                        name: bname,
                        bfile_hint,
                        args,
                    }) = cx.sigs.get(name).cloned()
                    {
                        return match self
                            .resolve_bundle_fields(cx, bname, bfile_hint, args, base.span)
                        {
                            Some(fields) => fields
                                .into_iter()
                                .find(|(fname, _)| fname == &field.name)
                                .map(|(_, fty)| fty)
                                // Field not found in bundle — already caught earlier
                                .unwrap_or(Ty::Unknown),
                            None => Ty::Unknown, // resolve_bundle_fields reported error
                        };
                    }
                    let bind_str = match bind {
                        Bind::In => "an input port",
                        Bind::Out => "an output port",
                        Bind::Wire => "a wire",
                        Bind::Reg => "a reg",
                        _ => unreachable!("guarded by the outer match arm"),
                    };
                    self.err(
                        cx.file,
                        base.span,
                        "E0105",
                        format!("`{name}` is {bind_str} — it has no fields"),
                        "`.` reads an enum variant (`State.Red`), an instance output (`add.sum`), or a bundle field (`bus.valid`)",
                    );
                    return Ty::Unknown;
                }
                Bind::Param => {
                    // A module-level int/bool parameter (`m.params`) — fn
                    // parameters never reach this branch (fn bodies get an
                    // empty `Scope`, handled below instead). A module param
                    // can never be bundle-typed (`ParamTy` is `Int`/`Bool`
                    // only), so this always errors — mirroring pass 6's
                    // wording from before names.rs started deferring `Param`
                    // field access generically to support bundle-typed fn
                    // params (see names.rs's `expr` field-access match).
                    self.err(
                        cx.file,
                        base.span,
                        "E0105",
                        format!("`{name}` is a parameter — it has no fields"),
                        "`.` reads an enum variant (`State.Red`), an instance output (`add.sum`), or a bundle field (`bus.valid`)",
                    );
                    return Ty::Unknown;
                }
                Bind::Enum(en) => {
                    // `State.Red` — legitimate enum-variant read. Pass 6
                    // (`names.rs`'s `!matches!(b, Bind::Enum(_))` guard)
                    // explicitly exempts `Bind::Enum` from its "no fields"
                    // error and only checks the variant name exists
                    // (E0103). It never resolves a real `Ty`, so this arm
                    // must — otherwise `field_ty` returns `Ty::Unknown` for
                    // every enum-variant expression, which silently no-ops
                    // both `expect_ty`'s mismatch check and the enum-vs-enum
                    // equality check in `ops.rs`.
                    return if en.variants.iter().any(|v| v.name.name == field.name) {
                        Ty::Enum(en)
                    } else {
                        Ty::Unknown // E0103 already reported
                    };
                }
                // Mem/Clock/Reset/Const/Bundle: names.rs never defers these —
                // pass 6 already reported the correctly-worded diagnostic
                // (`self.err` in `names::expr`'s generic `Some(b) if ...`
                // arm), so don't report a second, wrongly-worded one here.
                _ => return Ty::Unknown,
            }
        }
        // No `cx.sc.names` entry at all: a genuine fn parameter, found via
        // `cx.sigs` instead (seeded directly by `check_func_body_widths`).
        if let Some(sig_ty) = cx.sigs.get(name).cloned() {
            if let Ty::Bundle {
                name: bname,
                bfile_hint,
                args,
            } = sig_ty
            {
                // Bundle field access: resolve the bundle and return the field's type
                return match self.resolve_bundle_fields(cx, bname, bfile_hint, args, base.span) {
                    Some(fields) => fields
                        .into_iter()
                        .find(|(fname, _)| fname == &field.name)
                        .map(|(_, fty)| fty)
                        // Field not found in bundle — let emit report it, or it was already caught earlier
                        .unwrap_or(Ty::Unknown),
                    None => Ty::Unknown, // resolve_bundle_fields reported error
                };
            }
            // A non-bundle name accessing a field — `cx.sigs` here holds
            // either a fn parameter or a fn-body `let` local (both land in
            // `cx.sigs` with no `cx.sc.names` entry); no other pass ever
            // catches either case (field access on them is deferred
            // wholesale to this width pass), so it must be diagnosed here.
            self.err(
                cx.file,
                base.span,
                "E0105",
                format!("`{name}` has no fields"),
                "`.` reads an enum variant (`State.Red`), an instance output (`add.sum`), or a bundle field (`bus.valid`)",
            );
            return Ty::Unknown;
        }
        match self.lookup_enum(&cx.sc, name) {
            Some(en) if en.variants.iter().any(|v| v.name.name == field.name) => Ty::Enum(en),
            _ => Ty::Unknown, // E0103 already reported
        }
    }
}
