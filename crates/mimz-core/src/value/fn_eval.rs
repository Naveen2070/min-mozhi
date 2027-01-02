use super::binary::{cmp_lt, extend_bits};
use super::resize_to_width;
use super::*;

use crate::diag::Diag;

/// Evaluate a user-defined function call.
///
/// Args are evaluated in the CALLER's env, then bound to params in a child
/// env ([`FnEnv`]). Locals are evaluated in order in the child env. Finally
/// the body expression is evaluated. Width parity with the Verilog emitter
/// (which declares `reg [W-1:0]` for each local) is achieved by masking each
/// local's bound value to its `inferred_width` when the checker has set it.
pub(super) fn eval_fn_call<R: Resolver>(
    r: &mut R,
    name: &ast::Ident,
    args: &[Expr],
) -> Result<Val, Box<Diag>> {
    // Flatten each argument to one-or-more `Val`s: an `ArrayLit` expands to N
    // values in place (mirroring the emitter's own N-scalar call-argument
    // expansion, so both backends agree on argument order); every other
    // expression evaluates to exactly one `Val`, unchanged. Evaluated in the
    // CALLER's environment.
    let mut argv: Vec<Val> = Vec::new();
    for a in args {
        match &a.kind {
            ExprKind::ArrayLit(elems) => {
                for el in elems {
                    argv.push(eval(r, el)?);
                }
            }
            ExprKind::Ident(n) if r.array_len(n).is_some() => {
                // An array passed by name: its elements, `<name>_<i>`.
                for i in 0..r.array_len(n).unwrap_or(0) {
                    let element = Expr {
                        kind: ExprKind::Ident(format!("{n}_{i}")),
                        span: a.span,
                    };
                    argv.push(eval(r, &element)?);
                }
            }
            _ => argv.push(eval(r, a)?),
        }
    }
    // Immutable borrows of *r — no more &mut calls on r after this point.
    let consts = r.ints();
    let funcs = r.funcs().ok_or_else(|| {
        Box::new(
            Diag::new(
                name.span,
                format!(
                    "function `{}` cannot be called in this evaluation context \
                     (function table unavailable)",
                    name.name
                ),
            )
            .with_code("S0223"),
        )
    })?;
    let f = funcs.get(&name.name).ok_or_else(|| {
        Box::new(
            Diag::new(name.span, format!("undefined function `{}`", name.name)).with_code("S0224"),
        )
    })?;
    // Bind each param to its arg value(s), masked to the declared param type.
    // An array param consumes `len` consecutive `argv` slots and binds them
    // under `<param>_0`..`<param>_{len-1}` — the SAME `<name>_<i>` convention
    // the emitter uses for its scalar ports (Task 7), so a program's simulated
    // result and its emitted Verilog agree.
    let mut locals: BTreeMap<String, Val> = BTreeMap::new();
    let mut arrays: BTreeMap<String, u32> = BTreeMap::new();
    let mut ai = 0usize;
    for param in &f.params {
        match &param.ty {
            Type::Array { elem, len } => {
                // Length is a positive constant the checker already validated;
                // `try_from` guards against a corrupt/negative value cleanly.
                let n = u32::try_from(const_eval(len, consts)?).map_err(|_| {
                    Box::new(
                        Diag::new(
                            len.span,
                            format!("array `{}` has an invalid length", param.name.name),
                        )
                        .with_code("S0225"),
                    )
                })?;
                let (w, s) = type_width(elem, consts, param.name.span)?;
                for i in 0..n {
                    // `ai` can run past `argv` when the call site's argument
                    // count doesn't match this fn's arity — the checker
                    // (E0413/E0803) rejects that before eval normally, but
                    // this evaluator is also exercised directly on unchecked
                    // ASTs (fuzzing), so an out-of-range `ai` must be a clean
                    // `Err`, not an out-of-bounds panic.
                    let val = argv.get(ai).cloned().ok_or_else(|| {
                        Box::new(
                            Diag::new(
                                name.span,
                                format!(
                                    "function `{}` called with too few arguments (missing \
                                     element for array parameter `{}`)",
                                    name.name, param.name.name
                                ),
                            )
                            .with_code("S0226"),
                        )
                    })?;
                    ai += 1;
                    locals.insert(
                        format!("{}_{i}", param.name.name),
                        Val {
                            signed: s,
                            ..resize_to_width(val.clone(), w, val.signed)
                        },
                    );
                }
                arrays.insert(param.name.name.clone(), n);
            }
            other => {
                let (w, s) = type_width(other, consts, param.name.span)?;
                let val = argv.get(ai).cloned().ok_or_else(|| {
                    Box::new(
                        Diag::new(
                            name.span,
                            format!(
                                "function `{}` called with too few arguments (missing value \
                                 for parameter `{}`)",
                                name.name, param.name.name
                            ),
                        )
                        .with_code("S0226"),
                    )
                })?;
                ai += 1;
                locals.insert(
                    param.name.name.clone(),
                    Val {
                        signed: s,
                        ..resize_to_width(val.clone(), w, val.signed)
                    },
                );
            }
        }
    }
    let mut child = FnEnv {
        locals,
        consts: consts.clone(),
        funcs,
        arrays,
        params: &f.params,
    };
    // A parameter hides a constant of its name, such as the caller's `loop`
    // variable. The same goes for each `let`, where it binds.
    for param in &f.params {
        child.consts.remove(&param.name.name);
    }
    let v = match eval_fn_stmts(&mut child, &f.stmts)? {
        FnFlow::Returned(v) => v,
        FnFlow::FellThrough => eval(&mut child, &f.tail)?,
    };
    // Exactly how a parameter is bound: the declared type, not the value's own.
    let (w, s) = type_width(&f.ret, consts, name.span)?;
    Ok(Val {
        signed: s,
        ..resize_to_width(v, w, s)
    })
}

/// Whether a `fn`-body statement list produced an early `return` or ran off
/// the end (in which case the caller evaluates `tail` for the result).
enum FnFlow {
    Returned(Val),
    FellThrough,
}

/// Interpret one `fn`-body statement list. A `return` anywhere — including
/// inside a nested `if` — immediately propagates `FnFlow::Returned` up
/// through the recursion, mirroring the Verilog emitter's continuation-passing
/// lowering but using Rust's own early-return control flow instead of an
/// explicit continuation string.
fn eval_fn_stmts(env: &mut FnEnv, stmts: &[FnStmt]) -> Result<FnFlow, Box<Diag>> {
    for stmt in stmts {
        match stmt {
            FnStmt::Let(local) => {
                // An array-typed `let` expands to N scalar `<name>_<i>` locals,
                // the same `<name>_<i>` convention as an array param — so a
                // later `name[i]` resolves the right element (mirrors the
                // emitter's own array-`let` lowering, Task 8). `inferred_width`
                // is the ELEMENT width for an array `let` (checker's width pass).
                if let ExprKind::ArrayLit(elems) = &local.value.kind {
                    // `<<` self-determines its own (grown) width now
                    // (BUG-30, `docs/audit/bugs.md`) — the post-hoc
                    // re-mask below still reconciles against the let's
                    // declared width.
                    let ctx_w = local.inferred_width.get();
                    for (i, el) in elems.iter().enumerate() {
                        let v = eval(env, el)?;
                        let v = match ctx_w {
                            Some(w) => {
                                let sg = v.signed;
                                resize_to_width(v, w, sg)
                            }
                            None => v,
                        };
                        env.locals.insert(format!("{}_{i}", local.name.name), v);
                    }
                    env.consts.remove(&local.name.name);
                    env.arrays
                        .insert(local.name.name.clone(), elems.len() as u32);
                    continue;
                }
                let ctx_w = local.inferred_width.get();
                let v = eval(env, &local.value)?;
                let v = match ctx_w {
                    Some(w) => {
                        let sg = v.signed;
                        resize_to_width(v, w, sg)
                    }
                    None => v, // checker not run (e.g. bare sim test); trust the Val width
                };
                env.locals.insert(local.name.name.clone(), v);
                env.consts.remove(&local.name.name);
            }
            FnStmt::If { cond, then, els } => {
                let c = eval(env, cond)?;
                let truthy = if c.is_wide() {
                    !wide::is_zero(&c.to_limbs())
                } else {
                    c.masked() != 0
                };
                let branch = if truthy {
                    Some(then.as_slice())
                } else {
                    els.as_deref()
                };
                if let Some(body) = branch
                    && let FnFlow::Returned(v) = eval_fn_stmts(env, body)?
                {
                    return Ok(FnFlow::Returned(v));
                }
            }
            FnStmt::Return(expr) => {
                let v = eval(env, expr)?;
                return Ok(FnFlow::Returned(v));
            }
            FnStmt::Loop {
                var,
                lo,
                hi,
                body,
                span,
            } => {
                // Constants, and signed: `eval` would drop the sign.
                let lo_v = const_eval(lo, env.ints())?;
                let hi_v = const_eval(hi, env.ints())?;
                let count = hi_v.saturating_sub(lo_v).max(0);
                if count > REPEAT_BUDGET {
                    return Err(Box::new(
                        Diag::new(
                            *span,
                            format!(
                                "`loop` would unroll {count} times, over the limit of {REPEAT_BUDGET}"
                            ),
                        )
                        .with_code("S0227"),
                    ));
                }
                // The variable is a constant in each iteration, as in the
                // emitter, so that it adapts and folds like one (BUG-196). A
                // local of the same name is put aside meanwhile. `return`
                // stops the first iteration that reaches it.
                let mut i = lo_v;
                while i < hi_v {
                    let hidden = env.locals.remove(&var.name);
                    let outer = env.consts.insert(var.name.clone(), i);
                    let flow = eval_fn_stmts(env, body)?;
                    match outer {
                        Some(v) => env.consts.insert(var.name.clone(), v),
                        None => env.consts.remove(&var.name),
                    };
                    if let Some(v) = hidden {
                        env.locals.insert(var.name.clone(), v);
                    }
                    if let FnFlow::Returned(v) = flow {
                        return Ok(FnFlow::Returned(v));
                    }
                    i += 1;
                }
            }
            FnStmt::ForEach {
                var,
                source,
                body,
                span,
            } => {
                // `fn` bodies are interpreted directly (no pre-lowering pass
                // exists for them, unlike module items/on-blocks) — lower on
                // the spot, exactly where `emit_verilog/module/funcs.rs`'s
                // `emit_fn_stmts` already does the same thing for the exact
                // same reason (Task 7).
                if let Some(lowered) = ast::lower_foreach_fn(var, source, body, *span, env.params)
                    && let FnFlow::Returned(v) = eval_fn_stmts(env, &lowered)?
                {
                    return Ok(FnFlow::Returned(v));
                }
                // `None` = Elements-form source didn't resolve. The checker
                // rejects this (E0417) before `mimz build`/`mimz test` reach
                // here, but this evaluator also runs on unchecked ASTs
                // (fuzzing/`mimz sim` without checking) — silently skip,
                // matching `lower_foreach_item`'s own `None` handling
                // elsewhere in this codebase (e.g. elaborate/module.rs's
                // `collect_lowered_foreach`).
            }
            FnStmt::Error(_) => {} // parse-recovery placeholder; unreachable on the eval path
        }
    }
    Ok(FnFlow::FellThrough)
}

/// Child resolver for evaluating a user-defined function body.
///
/// Resolves param / local names from `locals` and const names from `consts`.
/// Module signals are NOT in scope (purity: functions are combinational and
/// side-effect-free, spec D8). Nested function calls work via `funcs`.
struct FnEnv<'a> {
    locals: BTreeMap<String, Val>,
    /// The file's constants, and the variable of each loop being unrolled.
    consts: BTreeMap<String, i128>,
    funcs: &'a HashMap<String, FuncDecl>,
    /// Array-typed names in scope (param or `let`), each mapped to its element
    /// count. Set in `eval_fn_call`'s param-binding and in `eval_fn_stmts`'s
    /// `FnStmt::Let` handling for an `ArrayLit` value — mirrors the emitter's
    /// own `ArrayScope` (Task 8). The elements live in `locals` as `<name>_<i>`.
    arrays: BTreeMap<String, u32>,
    /// The enclosing `fn`'s own parameter list — needed to resolve an
    /// Elements-form `foreach`'s source (`fn` bodies have no enclosing
    /// module to resolve against; see `ast::array_like_len_fn`).
    params: &'a [FnParam],
}

impl Resolver for FnEnv<'_> {
    fn signal(&mut self, name: &str) -> Result<Val, String> {
        if let Some(v) = self.locals.get(name) {
            return Ok(v.clone());
        }
        if let Some(c) = self.consts.get(name) {
            return Ok(Val::from_int(*c));
        }
        // `Resolver::signal` itself stays `String` (trait signature is out of
        // scope per the design's "leave the boundary alone" decision) — the
        // caller (`eval`'s `Ident`/`Index` arms) wraps this with the
        // enclosing `Expr`'s span into a real `Diag` (S0201).
        Err(format!(
            "unknown name `{name}` in function body (module signals are not in scope)"
        ))
    }
    fn ints(&self) -> &BTreeMap<String, i128> {
        &self.consts
    }
    fn is_constant(&self, name: &str) -> bool {
        !self.locals.contains_key(name) && self.consts.contains_key(name)
    }
    fn funcs(&self) -> Option<&HashMap<String, FuncDecl>> {
        Some(self.funcs)
    }
    fn array_len(&self, name: &str) -> Option<u32> {
        self.arrays.get(name).copied()
    }
}

/// `min`/`max` have one width whichever side wins, so a literal that wins
/// does not narrow the result.
fn wider_of(taken: &Val, a: &Val, b: &Val) -> Val {
    let kind = |v: &Val| crate::width_rules::Kind {
        width: v.width,
        signed: v.signed,
    };
    let width = crate::width_rules::joined(kind(a), kind(b)).width;
    let taken = taken.clone();
    if width > taken.width {
        let signed = taken.signed;
        resize_to_width(taken, width, signed)
    } else {
        taken
    }
}

/// The width of `abs(v)`, by `width_rules::builtin_result`.
fn abs_width(v: &Val) -> u32 {
    let x = crate::width_rules::Kind {
        width: v.width,
        signed: v.signed,
    };
    crate::width_rules::builtin_result(Builtin::Abs, x, None).map_or(v.width, |k| k.width)
}

pub(super) fn call<R: Resolver>(r: &mut R, func: Builtin, args: &[Expr]) -> Result<Val, Box<Diag>> {
    match func {
        Builtin::Extend => {
            let n = checked_width(const_eval(&args[1], r.ints())?, args[1].span)?;
            // `<<` self-determines its own (grown) width now (BUG-30,
            // `docs/audit/bugs.md`) — `args[0]` already evaluates to a
            // value wide enough to hold everything it could produce, so
            // no target width needs to reach it here anymore.
            let v = eval(r, &args[0])?;
            if n < v.width {
                return Err(Box::new(
                    Diag::new(
                        args[0].span,
                        format!(
                            "extend to {n} bits is narrower than the {}-bit value — use trunc",
                            v.width
                        ),
                    )
                    .with_code("S0228"),
                ));
            }
            if !v.is_wide() && n <= 128 {
                let signed = v.signed;
                Ok(Val::new(extend_bits(v, n), n, signed))
            } else {
                Ok(Val::new_wide(
                    wide::extend(&v.to_limbs(), v.width, n, v.signed),
                    n,
                    v.signed,
                ))
            }
        }
        Builtin::Trunc => {
            let v = eval(r, &args[0])?;
            let n = checked_width(const_eval(&args[1], r.ints())?, args[1].span)?;
            if !v.is_wide() {
                Ok(Val::new(v.masked() & mask(n), n, v.signed))
            } else {
                let mut limbs = v.to_limbs();
                wide::mask_to_width(&mut limbs, n);
                limbs.truncate(wide::limb_count(n));
                Ok(Val::new_wide(limbs, n, v.signed))
            }
        }
        Builtin::SignedCast => {
            let v = eval(r, &args[0])?;
            Ok(Val { signed: true, ..v })
        }
        Builtin::UnsignedCast => {
            let v = eval(r, &args[0])?;
            Ok(Val { signed: false, ..v })
        }
        Builtin::Encoding => {
            // An enum's runtime value is already plain bits by the time
            // `eval` sees it (mimz-sim resolves enum construction/field
            // access to numeric operations at elaboration time — there is
            // no separate runtime enum representation to strip away).
            // Identical to `UnsignedCast` immediately above.
            let v = eval(r, &args[0])?;
            Ok(Val { signed: false, ..v })
        }
        Builtin::Min => {
            let (a, b) = super::operands(r, &args[0], &args[1])?;
            Ok(wider_of(
                if cmp_lt(a.clone(), b.clone()) { &a } else { &b },
                &a,
                &b,
            ))
        }
        Builtin::Max => {
            let (a, b) = super::operands(r, &args[0], &args[1])?;
            Ok(wider_of(
                if cmp_lt(a.clone(), b.clone()) { &b } else { &a },
                &a,
                &b,
            ))
        }
        Builtin::Abs => {
            let v = eval(r, &args[0])?;
            // signed magnitude into width+1 (room for abs(MIN))
            if !v.is_wide() {
                let m = v.as_i128().unsigned_abs();
                let w = abs_width(&v);
                Ok(Val::new(m & mask(w), w, true))
            } else {
                let w = abs_width(&v);
                let extended = wide::extend(&v.to_limbs(), v.width, w, v.signed);
                let negated = wide::neg(&extended, w);
                let is_negative = v.signed && wide::bit_at(&v.to_limbs(), v.width - 1);
                let magnitude = if is_negative { negated } else { extended };
                Ok(Val::new_wide(magnitude, w, true))
            }
        }
        Builtin::Nand => {
            let v = eval(r, &args[0])?;
            let all_ones = if v.is_wide() {
                wide::count_ones(&v.to_limbs()) == v.width
            } else {
                v.masked() == mask(v.width)
            };
            Ok(Val::new(!all_ones as u128, 1, false))
        }
        Builtin::Nor => {
            let v = eval(r, &args[0])?;
            let any_set = if v.is_wide() {
                !wide::is_zero(&v.to_limbs())
            } else {
                v.masked() != 0
            };
            Ok(Val::new(!any_set as u128, 1, false))
        }
        Builtin::Xnor => {
            let v = eval(r, &args[0])?;
            let ones = if v.is_wide() {
                wide::count_ones(&v.to_limbs())
            } else {
                v.masked().count_ones()
            };
            Ok(Val::new(((ones & 1) == 0) as u128, 1, false))
        }
        // `clog2` is compile-time only — the checker rejects it as a runtime
        // value (E0407) and folds it in widths, so a checked program never lands
        // here.
        Builtin::Clog2 => Err(Box::new(
            Diag::new(
                args.first().map(|a| a.span).unwrap_or_default(),
                "clog2 is compile-time only",
            )
            .with_code("S0229"),
        )),
        Builtin::SyncDoubleFlop | Builtin::SyncPulse => {
            unreachable!(
                "sync.double_flop/sync.pulse must be lowered by \
                 ast::sync_prim_lower::expand_sync_prims before reaching the \
                 simulator's expression evaluator — elaborate_module already \
                 calls expand_sync_prims before the worklist runs, so this \
                 arm is reachable only via a checker-bypassing (or nested- \
                 const-if/repeat/foreach, out of scope for v1) call site"
            )
        }
    }
}
