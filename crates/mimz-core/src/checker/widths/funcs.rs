use std::collections::HashSet;

use super::*;

impl<'a> Checker<'a> {
    /// Inject payload binding types into `cx.sigs` for one match arm.
    /// Returns `(name, prev)` pairs so the caller can restore the prior state
    /// after checking the arm body. Silent — E0807 was already emitted at the
    /// enum's declaration site.
    pub(super) fn inject_arm_bindings(
        &mut self,
        cx: &mut Wcx<'a>,
        en: &'a EnumDecl,
        patterns: &[Pattern],
    ) -> Vec<(String, Option<Ty<'a>>)> {
        // A payload field type (e.g. `bits[SOME_CONST]`) must resolve
        // against the enum's OWN declaring file's consts, not the match
        // site's — the same cross-file distinction `EnumConstruct`'s width
        // check already makes (widths/expr.rs). Falls back to `cx.file`
        // only if the lookup somehow misses (defensive; `en` came from a
        // successfully-inferred `Ty::Enum`, so this file is always found).
        let enum_file = self
            .enums
            .get(&en.name.name)
            .and_then(|v| v.first())
            .map(|&(f, _)| f)
            .unwrap_or(cx.file);
        let mut injected = Vec::new();
        for p in patterns {
            if let Pattern::Variant {
                variant, bindings, ..
            } = p
                && let Some(ev) = en.variants.iter().find(|v| v.name.name == variant.name)
            {
                for (binding, field) in bindings.iter().zip(ev.fields.iter()) {
                    let ty = self.payload_ty(cx, en, enum_file, &field.ty);
                    match ty {
                        Ty::Bit | Ty::Bits(_) | Ty::Signed(_) => {
                            let prev = cx.sigs.insert(binding.name.clone(), ty);
                            cx.bind_over_loop_var(&binding.name);
                            injected.push((binding.name.clone(), prev));
                        }
                        _ => {} // Enum/Memory/Unknown — leave as Unknown (E0807 already reported)
                    }
                }
            }
        }
        injected
    }

    /// Width-check one function body (E0804). Functions are monomorphic —
    /// param types use file consts only, so each function is checked once.
    pub(super) fn check_func_body_widths(&mut self, file: usize, func: &'a FuncDecl) {
        let env = self.file_consts[file].clone();
        let mut cx = Wcx {
            inst_slots: HashMap::new(),
            loop_vars: Vec::new(),
            hiding: Vec::new(),
            module_env: Env::new(),
            file,
            sc: Rc::new(Scope {
                names: HashMap::new(),
            }),
            env,
            sigs: HashMap::new(),
        };
        // Seed the signal environment with concrete param types.
        for param in &func.params {
            let ty = self.resolve_ty(&mut cx, &param.ty);
            cx.sigs.insert(param.name.name.clone(), ty);
        }
        let ret_ty = self.resolve_ty(&mut cx, &func.ret);
        // The bundle types a literal `let` in this body can take.
        let shapes: Vec<Ty<'a>> = std::iter::once(ret_ty.clone())
            .chain(
                func.params
                    .iter()
                    .filter_map(|p| cx.sigs.get(&p.name.name).cloned()),
            )
            .filter(|t| matches!(t, Ty::Bundle { .. }))
            .collect();
        self.fn_bundles = shapes;
        self.check_fn_stmt_widths(&mut cx, &func.stmts, ret_ty.clone(), &func.name.name, false);
        // The tail is the guaranteed fallthrough — always checked, exactly
        // like every `return` expression.
        self.check_return_expr(&mut cx, &func.tail, ret_ty, &func.name.name);
    }

    /// Width-check one `fn`-body statement list. Folds `let` bindings into
    /// `cx.sigs` sequentially — a `let` bound BEFORE an `if` stays visible
    /// inside both branches and after, but a `let` bound INSIDE a branch is
    /// scoped to that branch only: `cx.sigs` is snapshotted before checking
    /// `then`, restored before checking `els` (so `then`'s bindings don't
    /// leak into `els`), and restored again after the `if` so nothing
    /// leaks into later statements or the tail. (An earlier version of this
    /// comment claimed a "flat scope model" shared with `on`-block
    /// `SeqStmt::If` as a deliberate simplification — see
    /// `check_fn_stmt_names`'s doc comment for why that claim was wrong and
    /// this was a real soundness gap, not a design choice.)
    fn check_fn_stmt_widths(
        &mut self,
        cx: &mut Wcx<'a>,
        stmts: &'a [FnStmt],
        ret_ty: Ty<'a>,
        func_name: &str,
        nested: bool,
    ) {
        // Names this block itself declares; the body's own block also holds
        // the parameters.
        let mut here: HashSet<String> = HashSet::new();
        // Names of the blocks around this one: a `let` of one assigns to it.
        let outer: HashSet<String> = if nested {
            cx.sigs.keys().cloned().collect()
        } else {
            HashSet::new()
        };
        for (at, stmt) in stmts.iter().enumerate() {
            match stmt {
                FnStmt::Let(local) => {
                    let mut ty = match self.literal_let_ty(cx, &local.value) {
                        Some(shape) => {
                            self.check_bundle_value(cx, &local.value, shape.clone(), func_name);
                            shape
                        }
                        None => self.infer_ty(cx, &local.value),
                    };
                    // A constant that a branch or loop re-binds is a variable:
                    // one `reg`, so one width and sign, like any other value
                    // (BUG-187).
                    if let Ty::CtInt(v) = &ty
                        && crate::ast::rebound_below(&stmts[at + 1..], &local.name.name)
                    {
                        ty = if v.signed {
                            Ty::Signed(u128::from(v.width))
                        } else {
                            bits(u128::from(v.width))
                        };
                    }
                    // A bundle `let` is one packed local, so re-binding keeps
                    // its bundle type, as a scalar keeps its width.
                    if let Some(prev) = cx.sigs.get(&local.name.name).cloned()
                        && (matches!(prev, Ty::Bundle { .. }) || matches!(ty, Ty::Bundle { .. }))
                        && !matches!(ty, Ty::Unknown)
                        && self.packed_shape(cx, &prev, local.span)
                            != self.packed_shape(cx, &ty, local.span)
                    {
                        self.err(
                            cx.file,
                            local.span,
                            "E0813",
                            format!(
                                "`{}` is re-bound here with a different type",
                                local.name.name
                            ),
                            "give this binding a different name",
                        );
                    }
                    // An array-typed `let` has no single register width — it
                    // lowers to N scalar `reg`s of the ELEMENT width. Record
                    // the element width so the emitter can size each
                    // `<name>_<i>` reg (emit_verilog `render_fn_decl`).
                    let w = reg_width(&ty);
                    // BUG-9: a `let` that shadows an existing name — an
                    // earlier `let` in this same straight-line body, or a
                    // `fn` parameter — at a DIFFERENT width can't share one
                    // Verilog `reg` declaration; the emitter used to emit
                    // two conflicting `reg` lines for the same identifier
                    // (real Verilog rejects the redeclaration). Same-width
                    // shadowing stays legal — it's the common fold/
                    // accumulator idiom (`foreach_sum.mimz`'s `let acc = acc
                    // +% v`), which the emitter safely dedupes to one `reg`.
                    // Likewise a `signed` value cannot re-bind an unsigned
                    // name, or the other way round (BUG-173).
                    // Nor an outer name's `let` inside a loop over that name:
                    // the backends disagree on what a later read means.
                    if cx.reads_loop_var(&local.name.name) {
                        self.err(
                            cx.file,
                            local.span,
                            "E0813",
                            format!(
                                "`{}` is the loop variable here, and also an outer name",
                                local.name.name
                            ),
                            "give this binding a different name",
                        );
                    }
                    // Only an array literal can be copied element by element.
                    if matches!(ty, Ty::Array { .. })
                        && !matches!(local.value.kind, ExprKind::ArrayLit(_))
                    {
                        self.err(
                            cx.file,
                            local.value.span,
                            "E0414",
                            "a `let` cannot copy a whole array".to_string(),
                            "write the elements out, as in `[a[0], a[1]]`",
                        );
                    }
                    // Only an outer block's name: a re-binding in the same
                    // block gets a `reg` of its own.
                    let assigns =
                        !here.contains(&local.name.name) && outer.contains(&local.name.name);
                    if assigns
                        && let Some(prev) = cx.sigs.get(&local.name.name)
                        && changes_kind(prev, &ty)
                    {
                        self.err(
                            cx.file,
                            local.span,
                            "E0813",
                            format!(
                                "`{}` is re-bound here as another kind of array or value",
                                local.name.name
                            ),
                            "give this binding a different name",
                        );
                    }
                    if assigns
                        && let Some(prev) = cx.sigs.get(&local.name.name)
                        && let (Some(was), Some(now)) = (is_signed(prev), stored_sign(&ty))
                        && was != now
                        && reg_width(prev) == w
                    {
                        self.err(
                            cx.file,
                            local.span,
                            "E0813",
                            format!(
                                "`{}` is re-bound here with a different signedness",
                                local.name.name
                            ),
                            "give this binding a different name: both share one Verilog \
                             declaration, which is `signed` or not",
                        );
                    }
                    if let (Some(new_w), Some(prev_ty)) = (w, cx.sigs.get(&local.name.name))
                        && let Some(prev_w) = reg_width(prev_ty)
                        && prev_w != new_w
                    {
                        self.err(
                            cx.file,
                            local.span,
                            "E0813",
                            format!(
                                "`{}` is re-bound here at a different width ({new_w} bits) \
                                 than its earlier binding ({prev_w} bits)",
                                local.name.name
                            ),
                            format!(
                                "give this binding a different name instead of shadowing \
                                 `{}` — a `let` may re-bind a name at the SAME width \
                                 (the usual fold/accumulator pattern) but not a different one, \
                                 since both must share one fixed-width Verilog declaration",
                                local.name.name
                            ),
                        );
                    }
                    // A loop body is checked once for each value of its
                    // variable, and one `reg` serves them all.
                    if let (Some(now), Some(before)) = (w, local.inferred_width.get())
                        && now != before
                        && !matches!(ty, Ty::CtInt(_))
                    {
                        self.err(
                            cx.file,
                            local.span,
                            "E0813",
                            format!(
                                "`{}` is {before} bits wide in one iteration and {now} in another",
                                local.name.name
                            ),
                            "give the value one width, for example with `extend`",
                        );
                    }
                    if let Some(w) = w {
                        local.inferred_width.set(Some(w));
                        let negative = matches!(&ty, Ty::CtInt(v) if v.signed);
                        local
                            .inferred_signed
                            .set(negative || is_signed(&ty) == Some(true));
                    }
                    if !assigns {
                        here.insert(local.name.name.clone());
                    }
                    cx.sigs.insert(local.name.name.clone(), ty);
                }
                FnStmt::If { cond, then, els } => {
                    self.check_cond(cx, cond);
                    let sigs_before = cx.sigs.clone();
                    self.check_fn_stmt_widths(cx, then, ret_ty.clone(), func_name, true);
                    if let Some(els) = els {
                        cx.sigs = sigs_before.clone();
                        self.check_fn_stmt_widths(cx, els, ret_ty.clone(), func_name, true);
                    }
                    cx.sigs = sigs_before;
                }
                FnStmt::Return(expr) => {
                    self.check_return_expr(cx, expr, ret_ty.clone(), func_name);
                }
                FnStmt::Loop {
                    var, lo, hi, body, ..
                } => {
                    // Bounds that do not const-eval were reported by pass 6.
                    let (Ok(lo_v), Ok(hi_v)) = (
                        consteval::eval(lo, &cx.env).map(|v| v.to_i128_saturating()),
                        consteval::eval(hi, &cx.env).map(|v| v.to_i128_saturating()),
                    ) else {
                        continue;
                    };
                    let values: Vec<i128> = if hi_v.saturating_sub(lo_v) > MAX_REPEAT_CHECKS {
                        vec![lo_v, lo_v + 1, hi_v - 1]
                    } else {
                        (lo_v..hi_v).collect()
                    };
                    let hides = cx.enter_loop(&var.name);
                    let sigs_before = cx.sigs.clone();
                    for v in values {
                        let shadowed = cx
                            .env
                            .insert(var.name.clone(), consteval::ConstVal::from_i128(v));
                        cx.sigs = sigs_before.clone();
                        let before = self.diags.len();
                        self.check_fn_stmt_widths(cx, body, ret_ty.clone(), func_name, true);
                        self.unshadow(cx, &var.name, shadowed);
                        if self.diags.len() > before {
                            break; // one iteration's worth of errors is enough
                        }
                    }
                    cx.sigs = sigs_before;
                    cx.leave_loop(hides);
                }
                // Same "raw body + cx.env/cx.sigs shadow" delegation as
                // `ModuleItem::ForEach`/`SeqStmt::ForEach` above, for the
                // same cross-file `'a` reason. `cx.sigs` is snapshotted and
                // restored the same way `FnStmt::Loop` above does (a `fn`
                // body's `let`-scoping means bindings made inside the loop
                // body must not leak past it) — the Elements form's `var`
                // binding is exactly such a binding (it's lowered to a real
                // `FnStmt::Let` by `ast::lower_foreach_fn`; injecting its
                // type into `cx.sigs` here has the same scoping effect
                // without needing that lowered node to exist).
                FnStmt::ForEach {
                    var, source, body, ..
                } => match source {
                    ForEachSource::Range { lo, hi } => {
                        let (Ok(lo_v), Ok(hi_v)) = (
                            consteval::eval(lo, &cx.env).map(|v| v.to_i128_saturating()),
                            consteval::eval(hi, &cx.env).map(|v| v.to_i128_saturating()),
                        ) else {
                            continue; // bounds reported by pass 6
                        };
                        let values: Vec<i128> = if hi_v.saturating_sub(lo_v) > MAX_REPEAT_CHECKS {
                            vec![lo_v, lo_v + 1, hi_v - 1]
                        } else {
                            (lo_v..hi_v).collect()
                        };
                        let hides = cx.enter_loop(&var.name);
                        let sigs_before = cx.sigs.clone();
                        for v in values {
                            let shadowed = cx
                                .env
                                .insert(var.name.clone(), consteval::ConstVal::from_i128(v));
                            cx.sigs = sigs_before.clone();
                            let before = self.diags.len();
                            self.check_fn_stmt_widths(cx, body, ret_ty.clone(), func_name, true);
                            self.unshadow(cx, &var.name, shadowed);
                            if self.diags.len() > before {
                                break;
                            }
                        }
                        cx.sigs = sigs_before;
                        cx.leave_loop(hides);
                    }
                    ForEachSource::Elements(arr) => {
                        let elem_ty = match cx.sigs.get(&arr.name).cloned() {
                            Some(Ty::Array {
                                elem_width,
                                elem_signed,
                                ..
                            }) => {
                                if elem_signed {
                                    Ty::Signed(elem_width)
                                } else {
                                    bits(elem_width)
                                }
                            }
                            // Reported by pass 6, or by the `let`'s own check.
                            None | Some(Ty::Unknown) => continue,
                            // A `let` or an outer element has taken the name.
                            Some(_) => {
                                self.err(
                                    cx.file,
                                    arr.span,
                                    "E0417",
                                    format!("`{}` is not an array here", arr.name),
                                    "give the binding that took the array's name another name",
                                );
                                continue;
                            }
                        };
                        let sigs_before = cx.sigs.clone();
                        cx.sigs.insert(var.name.clone(), elem_ty);
                        cx.bind_over_loop_var(&var.name);
                        self.check_fn_stmt_widths(cx, body, ret_ty.clone(), func_name, true);
                        cx.unbind();
                        cx.sigs = sigs_before;
                    }
                },
                FnStmt::Error(_) => {} // parse-recovery placeholder
            }
        }
    }

    /// Like `check_return_ty`, but takes the raw expression (not a
    /// pre-inferred `Ty`) so a bundle-literal return/tail can be
    /// field-checked against `ret_ty` — `infer_ty` alone always returns
    /// `Ty::Unknown` for a `BundleLit` (it has no fixed shape without
    /// top-down context), so `check_return_ty` never got a chance today.
    fn check_return_expr(
        &mut self,
        cx: &mut Wcx<'a>,
        expr: &'a Expr,
        ret_ty: Ty<'a>,
        func_name: &str,
    ) {
        if matches!(ret_ty, Ty::Bundle { .. }) {
            self.check_bundle_value(cx, expr, ret_ty, func_name);
            return;
        }
        let ty = self.infer_ty(cx, expr);
        self.check_return_ty(cx, expr.span, ty, ret_ty, func_name);
    }

    /// Check `expr` against the bundle type `want`, following `if` and `match`
    /// down to each literal so its fields are checked (BUG-10).
    fn check_bundle_value(
        &mut self,
        cx: &mut Wcx<'a>,
        expr: &'a Expr,
        want: Ty<'a>,
        func_name: &str,
    ) {
        match &expr.kind {
            ExprKind::BundleLit(inits) => {
                if let Ty::Bundle {
                    name,
                    bfile_hint,
                    args,
                } = want
                {
                    self.check_bundle_lit(cx, name, bfile_hint, args, inits, expr.span);
                }
            }
            ExprKind::IfExpr { cond, then, els } => {
                self.check_cond(cx, cond);
                self.check_bundle_value(cx, then, want.clone(), func_name);
                self.check_bundle_value(cx, els, want, func_name);
            }
            ExprKind::Match { scrutinee, arms } => {
                let on = self.infer_ty(cx, scrutinee);
                for arm in arms {
                    let injected = match &on {
                        Ty::Enum(en) => self.inject_arm_bindings(cx, en, &arm.patterns),
                        _ => Vec::new(),
                    };
                    self.check_bundle_value(cx, &arm.value, want.clone(), func_name);
                    for (name, prev) in injected {
                        match prev {
                            Some(ty) => cx.sigs.insert(name, ty),
                            None => cx.sigs.remove(&name),
                        };
                    }
                }
            }
            _ => {
                let ty = self.infer_ty(cx, expr);
                self.check_return_ty(cx, expr.span, ty, want, func_name);
            }
        }
    }

    /// What a `let` of type `ty` holds: a bundle's fields in order with their
    /// widths, so the same bundle with another parameter differs.
    fn packed_shape(&mut self, cx: &mut Wcx<'a>, ty: &Ty<'a>, span: Span) -> Vec<(String, String)> {
        if let Ty::Bundle {
            name,
            bfile_hint,
            args,
        } = *ty
            && let Some(fields) = self.resolve_bundle_fields(cx, name, bfile_hint, args, span)
        {
            return fields.into_iter().map(|(f, t)| (f, show(&t))).collect();
        }
        vec![(String::new(), show(ty))]
    }

    /// The bundle type a literal `let` value takes: the first of the return
    /// type and the bundle parameters with exactly the literal's fields. `None`
    /// when `value` holds no literal.
    fn literal_let_ty(&mut self, cx: &mut Wcx<'a>, value: &'a Expr) -> Option<Ty<'a>> {
        let inits = first_literal(value)?;
        for shape in self.fn_bundles.clone() {
            if let Ty::Bundle {
                name,
                bfile_hint,
                args,
            } = shape
                && let Some(fields) =
                    self.resolve_bundle_fields(cx, name, bfile_hint, args, value.span)
                && fields.len() == inits.len()
                && inits
                    .iter()
                    .all(|i| fields.iter().any(|(f, _)| *f == i.name.name))
            {
                return Some(shape);
            }
        }
        self.err(
            cx.file,
            value.span,
            "E0901",
            "this bundle literal matches no bundle the function takes or returns",
            "a `let` literal takes the bundle type of the result or of a parameter \
             with the same fields; write all of them",
        );
        Some(Ty::Unknown)
    }

    /// Shared E0804 check: does `ty` (a `return` expression's or the tail's
    /// inferred type) match the function's declared return type? Extracted
    /// so both `return` sites and the tail use identical logic.
    fn check_return_ty(
        &mut self,
        cx: &mut Wcx<'a>,
        span: Span,
        ty: Ty<'a>,
        ret_ty: Ty<'a>,
        func_name: &str,
    ) {
        match (ty, ret_ty) {
            (Ty::Unknown, _) | (_, Ty::Unknown) => {}
            (Ty::CtInt(v), t) => self.fit(cx, span, &v, t),
            (g, t) if same(&g, &t) => {}
            (g @ Ty::Bundle { .. }, t @ Ty::Bundle { .. }) => {
                match self.bundle_shape_match(cx, t, g, span) {
                    BundleShapeMatch::Compatible => {}
                    BundleShapeMatch::MissingField(field) => {
                        self.err(
                            cx.file,
                            span,
                            "E0910",
                            format!(
                                "function `{func_name}` returns a bundle missing field \
                                 `{field}`, which the declared return type requires"
                            ),
                            "structural matching allows extra fields on the returned bundle, \
                             but never fewer — add the missing field, or return a bundle that \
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
                            span,
                            "E0804",
                            format!(
                                "function `{func_name}` returns field `{field}` as {got}, but \
                                 the declared return type expects {expected}"
                            ),
                            "widths/types must match exactly — nothing resizes implicitly at \
                             a bundle field boundary",
                        );
                    }
                }
            }
            (g, t) => {
                self.err(
                    cx.file,
                    span,
                    "E0804",
                    format!(
                        "function `{func_name}` body is {}, but the declared return type is {}",
                        show(&g),
                        show(&t)
                    ),
                    format!(
                        "the return expression must match the declared return type exactly — \
                         use `extend`, `trunc`, or a slice to resize (spec/02 section 5); \
                         the target here is {}",
                        show(&t)
                    ),
                );
            }
        }
    }

    /// Resolve a function parameter or return type under the function's
    /// file const env. Silent — the function's own body check owns any
    /// type-resolution errors. Called by the [`ExprKind::FnCall`] width
    /// handler in `widths/expr.rs` (mirrors the port-type resolution in
    /// [`Self::check_inst_widths`] / `widths/insts.rs`).
    pub(super) fn fn_type_for_file(&mut self, ffile: usize, ty: &'a Type) -> Ty<'a> {
        let fenv = self.file_consts[ffile].clone();
        self.type_over(ffile, fenv, ty)
    }

    /// The type of a payload field of `en`. A file's enum is written over that
    /// file's constants; a module's own, over the module's constants and
    /// parameters too.
    pub(super) fn payload_ty(
        &mut self,
        cx: &Wcx<'a>,
        en: &'a EnumDecl,
        enum_file: usize,
        ty: &'a Type,
    ) -> Ty<'a> {
        let of_a_file = (self.enums.get(&en.name.name))
            .is_some_and(|v| v.iter().any(|&(_, d)| std::ptr::eq(d, en)));
        if of_a_file {
            self.fn_type_for_file(enum_file, ty)
        } else {
            self.type_over(cx.file, cx.module_env.clone(), ty)
        }
    }

    fn type_over(&mut self, ffile: usize, fenv: Env, ty: &'a Type) -> Ty<'a> {
        let mut fcx = Wcx {
            inst_slots: HashMap::new(),
            loop_vars: Vec::new(),
            hiding: Vec::new(),
            module_env: Env::new(),
            file: ffile,
            sc: Rc::new(Scope {
                names: HashMap::new(),
            }),
            env: fenv,
            sigs: HashMap::new(),
        };
        self.resolve_ty_silent(&mut fcx, ty)
    }
}

/// Whether one `reg`, or set of them, cannot hold both: an array and a value,
/// or arrays that differ.
fn changes_kind(was: &Ty, now: &Ty) -> bool {
    match (was, now) {
        (Ty::Unknown, _) | (_, Ty::Unknown) => false,
        (Ty::Array { .. }, _) | (_, Ty::Array { .. }) => !super::same(was, now),
        _ => false,
    }
}

/// Whether a value of type `ty` is `signed`; `None` for a constant, which
/// takes the signedness of what it meets.
fn is_signed(ty: &Ty) -> Option<bool> {
    match ty {
        Ty::Signed(_) => Some(true),
        Ty::Bit | Ty::Bits(_) => Some(false),
        Ty::Array { elem_signed, .. } => Some(*elem_signed),
        _ => None,
    }
}

/// The width of the `reg` that holds a `let` of type `ty`; an enum's is its
/// tag and widest payload (BUG-172).
fn reg_width(ty: &Ty) -> Option<u32> {
    match ty {
        Ty::Enum(e) => e.inferred_total_width.get(),
        _ => scalar_width(ty),
    }
}

/// The sign a value of type `ty` has once it is stored in an outer `reg`: a
/// constant is `signed` only if it is negative.
fn stored_sign(ty: &Ty) -> Option<bool> {
    match ty {
        Ty::CtInt(v) => Some(v.signed),
        _ => is_signed(ty),
    }
}

/// The fields of the first bundle literal `e` is, or chooses between.
fn first_literal(e: &Expr) -> Option<&[crate::ast::FieldInit]> {
    match &e.kind {
        ExprKind::BundleLit(inits) => Some(inits),
        ExprKind::IfExpr { then, els, .. } => first_literal(then).or_else(|| first_literal(els)),
        ExprKind::Match { arms, .. } => arms.iter().find_map(|a| first_literal(&a.value)),
        _ => None,
    }
}
