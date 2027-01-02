//! Event-driven, two-phase simulation kernel (Phase 1.5, step B2).
//!
//! Interprets a [`Design`] (from [`super::elaborate`]) over clock cycles.
//! Registers initialize to their reset value. Each rising edge of a clock:
//! settle the combinational layer from the current register state + inputs,
//! compute every register's next value (synchronous active-high reset wins,
//! else the `on`-block result), then **commit all registers at once**. That
//! two-phase update is what makes non-blocking `<-` semantics exact: a register
//! read during the cycle always sees the *old* value.
//!
//! Reset is synthesized exactly as the emitter does it — when a declared reset
//! is high, every register in that clock's domain takes its reset value — so a
//! run matches the Verilog the backend emits (the differential oracle, B8).
//!
//! [`Sim::snapshot`] returns every signal's current value: the per-cycle seam
//! the VCD writer and the console tracer (B5) both consume.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use mimz_core::REPEAT_BUDGET;
use mimz_core::ast::{AssertStmt, Edge, Expr, FuncDecl, SeqStmt};
use mimz_core::span::Span;

use super::elaborate::{Design, Width};
use super::value::{self, Resolver, Val};
use super::wide;
use crate::sim::Diag;

// BUG-43 (docs/audit/bugs.md): this file used to carry its own
// byte-identical copy of a zero-padding `remask_to_width`. The one rule
// now lives at `value::resize_to_width`, which sign-extends a signed
// source instead of dropping its sign — three copies of one resize rule
// was the same drift surface GAP-1 describes.
use super::value::resize_to_width as remask_to_width;

/// A running simulation of one elaborated [`Design`].
pub struct Sim {
    design: Design,
    /// Declared width of every signal — inputs, outputs, wires, registers, and
    /// the 1-bit clocks/resets — for masking set and computed values.
    widths: BTreeMap<String, Width>,
    /// Current values of the leaf signals the testbench drives: inputs, clocks,
    /// and resets. Wires/outputs are derived; registers live in `regs`.
    leaves: BTreeMap<String, Val>,
    /// Current register state.
    regs: BTreeMap<String, Val>,
    /// Written memory cells, keyed by (memory name, address). Sparse: a cell
    /// absent here reads as its memory's init value (power-on seed).
    mems: BTreeMap<(String, u128), Val>,
    /// Per-memory metadata for the resolver (element width, init, depth).
    mem_meta: BTreeMap<String, MemInfo>,
    /// Hit counts for every `cover`, keyed by `CoverStmt.span.start` (a
    /// stable, unique key per source occurrence — no separate id-assignment
    /// pass needed, mirrors the emitter's own span-derived counter naming,
    /// GAP-6 follow-up).
    cover_hits: BTreeMap<usize, u64>,
}

/// What the resolver and writer need to know about a memory without scanning
/// `design.mems`: the element width, the init value returned for an unwritten
/// or out-of-range cell, and the depth (writes past it are dropped, as in
/// Verilog).
#[derive(Clone)]
struct MemInfo {
    width: Width,
    init: mimz_core::checker::consteval::ConstVal,
    depth: u128,
}

impl Sim {
    /// Build a simulation: registers at their reset value, every drivable leaf
    /// (inputs/clocks/resets) at 0.
    pub fn new(design: Design) -> Sim {
        let one = Width {
            bits: 1,
            signed: false,
        };
        let mut widths = BTreeMap::new();
        for s in design
            .inputs
            .iter()
            .chain(&design.outputs)
            .chain(&design.wires)
        {
            widths.insert(s.name.clone(), s.width);
        }
        for r in &design.regs {
            widths.insert(r.name.clone(), r.width);
        }
        for c in &design.clocks {
            widths.insert(c.clone(), one);
        }
        for r in &design.resets {
            widths.insert(r.clone(), one);
        }

        let mut leaves = BTreeMap::new();
        for s in &design.inputs {
            leaves.insert(
                s.name.clone(),
                value::from_u128_at_width(0, s.width.bits, s.width.signed),
            );
        }
        for c in &design.clocks {
            leaves.insert(c.clone(), Val::new(0, 1, false));
        }
        for r in &design.resets {
            leaves.insert(r.clone(), Val::new(0, 1, false));
        }
        let mut regs = BTreeMap::new();
        for r in &design.regs {
            regs.insert(
                r.name.clone(),
                value::from_const_at_width(&r.reset, r.width.bits, r.width.signed),
            );
        }
        // Memories start empty (sparse): an unwritten cell reads its init value.
        let mut mem_meta = BTreeMap::new();
        for mem in &design.mems {
            mem_meta.insert(
                mem.name.clone(),
                MemInfo {
                    width: mem.width,
                    init: mem.init.clone(),
                    depth: mem.depth,
                },
            );
        }
        Sim {
            design,
            widths,
            leaves,
            regs,
            mems: BTreeMap::new(),
            mem_meta,
            cover_hits: BTreeMap::new(),
        }
    }

    /// Drive a leaf signal (an input, clock, or reset) from an already-typed
    /// [`Val`], RESIZING it to the signal's declared width — sign-extending
    /// when the source is signed.
    ///
    /// BUG-43 (`docs/audit/bugs.md`): [`Sim::set`] cannot do this. It takes a
    /// raw `Bits` pattern with no source width or signedness, so a caller that
    /// evaluates an expression and hands over `v.bits_masked()` has already
    /// destroyed the sign — a test block's `p = -9` arrived as the 5-bit
    /// pattern `0b10111` and zero-padded into `signed[6]` as 23 instead of 55.
    /// Callers holding a `Val` must use this; callers holding a raw
    /// bit pattern (peripherals, clock/reset toggles) keep using `set`.
    pub fn set_val(&mut self, name: &str, value: Val) -> Result<(), Box<Diag>> {
        match self.widths.get(name) {
            Some(w) if self.leaves.contains_key(name) => {
                let val = remask_to_width(value, w.bits, w.signed);
                self.leaves.insert(name.to_string(), val);
                self.apply_async_reset(name);
                Ok(())
            }
            _ => Err(self.not_a_leaf(name)),
        }
    }

    /// Drive a leaf signal (an input, clock, or reset) to `value`, masked to its
    /// declared width. Errors if `name` is not a drivable leaf.
    ///
    /// `value` is a raw bit pattern already in the signal's own encoding —
    /// there is no source width to extend from, so this masks/zero-pads. Use
    /// [`Sim::set_val`] when the value came from evaluating an expression.
    pub fn set(&mut self, name: &str, value: value::Bits) -> Result<(), Box<Diag>> {
        match self.widths.get(name) {
            Some(w) if self.leaves.contains_key(name) => {
                let val = match value {
                    value::Bits::Small(b) if w.bits <= 128 => Val::new(b, w.bits, w.signed),
                    value::Bits::Small(b) => {
                        Val::new_wide(value::wide_limbs_from_u128(b, w.bits), w.bits, w.signed)
                    }
                    value::Bits::Wide(limbs) => Val::new_wide(limbs, w.bits, w.signed),
                };
                self.leaves.insert(name.to_string(), val);
                self.apply_async_reset(name);
                Ok(())
            }
            _ => Err(self.not_a_leaf(name)),
        }
    }

    /// An `async reset` clears its registers the instant it is raised, with
    /// no clock edge (BUG-159).
    fn apply_async_reset(&mut self, name: &str) {
        if self.leaves.get(name).is_none_or(|v| v.lsb() != 1) {
            return;
        }
        for reg in &self.design.regs {
            if reg
                .reset_by
                .as_ref()
                .is_some_and(|rr| rr.is_async && rr.signal == name)
            {
                self.regs.insert(
                    reg.name.clone(),
                    value::from_const_at_width(&reg.reset, reg.width.bits, reg.width.signed),
                );
            }
        }
    }

    /// The shared `S0239` for `set`/`set_val` — one message, two callers.
    fn not_a_leaf(&self, name: &str) -> Box<Diag> {
        Box::new(
            Diag::new(
                mimz_core::span::Span::default(),
                format!(
                    "`{name}` is not a drivable input/clock/reset of `{}`",
                    self.design.module
                ),
            )
            .with_code("S0239"),
        )
    }

    /// Read the current value of any signal — a leaf (input/clock/reset), a
    /// register, or a combinational wire/output (settled on demand).
    pub fn peek(&self, name: &str) -> Result<value::Bits, Box<Diag>> {
        if let Some(v) = self.leaves.get(name) {
            return Ok(v.bits_masked());
        }
        if let Some(v) = self.regs.get(name) {
            return Ok(v.bits_masked());
        }
        let mut env = self.comb_env();
        Ok(env
            .signal(name)
            .map_err(|msg| Box::new(Diag::new(mimz_core::span::Span::default(), msg)))?
            .bits_masked())
    }

    /// Advance one full period of `clock`: the rising edge, then the falling
    /// edge. A register/process acts only in its own edge phase, so a
    /// pure-`rise` design behaves exactly as before (the fall phase is a no-op);
    /// a mixed design sees `posedge` regs update before `negedge` regs within the
    /// period, matching Verilog (and the Icarus differential).
    pub fn tick(&mut self, clock: &str) -> Result<(), Box<Diag>> {
        self.tick_edge(clock, Edge::Rise)?;
        self.tick_edge(clock, Edge::Fall)?;
        Ok(())
    }

    /// One edge of `clock` (two-phase commit, see the module doc): the regs and
    /// processes bound to `clock` whose `edge` matches update; everything else
    /// holds. Synchronous active-high reset wins over the `on`-block result.
    /// Public within the sim so [`super::run`] can sample BETWEEN the rising and
    /// falling edges (matching the Verilog testbench's mid-cycle sample point).
    pub(super) fn tick_edge(&mut self, clock: &str, edge: Edge) -> Result<(), Box<Diag>> {
        // Each register is cleared by ITS OWN reset (`Reg::reset_by`), not by
        // "any reset in the design" (BUG-79): a child wired to a different
        // reset than its parent keeps its value when only the parent's reset
        // is high. A register with no reset is never cleared.
        let reset_high =
            |sim: &Self, name: &str| sim.leaves.get(name).is_some_and(|v| v.lsb() == 1);
        let is_reset = |sim: &Self, reg: &mimz_core::elaborate::Reg| {
            reg.reset_by
                .as_ref()
                .is_some_and(|rr| reset_high(sim, &rr.signal))
        };

        // Start from the current registers (hold-by-default), overlay this
        // edge's updates, then commit. Memory holds across reset (power-on
        // init only — the reset line clears registers, not memory). A design
        // with no memories pays nothing here: no clone, no commit (keeps the
        // mem-free kernel hot path byte-for-byte as before A4).
        let has_mems = !self.mem_meta.is_empty();
        let mut next = self.regs.clone();
        let mut next_mems = if has_mems {
            self.mems.clone()
        } else {
            BTreeMap::new()
        };
        // `cover_hits` is tallied into a local map, not `self.cover_hits`
        // directly — `env` (below) holds an immutable borrow of `self`
        // for this whole loop (needed to evaluate every proc's `cond`s
        // against the same settled state), so a simultaneous `&mut
        // self.cover_hits` would conflict with it. Merged into the real
        // field once `env`'s borrow ends.
        let mut new_hits: BTreeMap<usize, u64> = BTreeMap::new();
        let mut env = self.comb_env();
        for proc in &self.design.procs {
            // A block is skipped while ITS module is in reset, memory
            // writes included, as the Verilog `if (rst) .. else` does.
            let held = proc.reset.as_deref().is_some_and(|r| reset_high(self, r));
            if proc.clock == clock && proc.edge == edge && !held {
                run_seq(
                    &mut env,
                    &proc.body,
                    &mut next,
                    &mut next_mems,
                    &self.widths,
                    &mut new_hits,
                )?;
            }
        }
        drop(env);
        for (span_start, hits) in new_hits {
            *self.cover_hits.entry(span_start).or_insert(0) += hits;
        }
        // Reset wins over the `on`-block result, register by register.
        for reg in &self.design.regs {
            if reg.clock == clock && reg.edge == edge && is_reset(self, reg) {
                next.insert(
                    reg.name.clone(),
                    value::from_const_at_width(&reg.reset, reg.width.bits, reg.width.signed),
                );
            }
        }
        self.regs = next;
        if has_mems {
            self.mems = next_mems;
        }
        self.check_comb_asserts()?;
        self.tally_comb_covers()?;
        Ok(())
    }

    /// Evaluate every combinational `assert` (GAP-6) against the current
    /// settled state. Called from `tick_edge` (every clocked path) and
    /// from `comb_run`'s per-vector loop (the one clockless path) — those
    /// are the two points state is known consistent.
    pub fn check_comb_asserts(&self) -> Result<(), Box<Diag>> {
        let mut env = self.comb_env();
        for a in &self.design.asserts {
            if value::eval(&mut env, &a.cond)?.lsb() != 1 {
                return Err(Box::new(assert_failed_diag(a)));
            }
        }
        Ok(())
    }

    /// Tally every combinational `cover` (GAP-6 follow-up) against the
    /// current settled state — same two call sites `check_comb_asserts`
    /// uses (`tick_edge`'s tail, `comb_run`'s per-vector loop), since those
    /// are the two points state is known consistent. Never returns an
    /// `Err` for a `cover` itself (it can't fail) — the `Result` exists
    /// only because evaluating `cond` can (the same reason
    /// `check_comb_asserts` returns one).
    pub fn tally_comb_covers(&mut self) -> Result<(), Box<Diag>> {
        // Same borrow-splitting reason as `tick_edge`'s own cover tally:
        // `env` holds an immutable borrow of `self` for this whole loop, so
        // hits accumulate into a local map first, merged into the real
        // field once that borrow ends.
        let mut new_hits: Vec<usize> = Vec::new();
        {
            let mut env = self.comb_env();
            for c in &self.design.covers {
                if value::eval(&mut env, &c.cond)?.lsb() == 1 {
                    new_hits.push(c.span.start);
                }
            }
        }
        for span_start in new_hits {
            *self.cover_hits.entry(span_start).or_insert(0) += 1;
        }
        Ok(())
    }

    /// Current hit counts, keyed by `CoverStmt.span.start`. Read by
    /// `cover_report` (below) and by `mimz test`/`mimz sim`/the playground
    /// (Task 10) to build the printed summary.
    pub fn cover_hits(&self) -> &BTreeMap<usize, u64> {
        &self.cover_hits
    }

    /// The elaborated design this simulation is running — needed by callers
    /// that build a [`cover_report`] after `design` has been moved into
    /// [`Sim::new`] (GAP-6 follow-up: `run`/`comb_run`/`run_test_with_mode`
    /// all construct their `Timeline`/`Outcome` after that move).
    pub fn design(&self) -> &Design {
        &self.design
    }

    /// A snapshot of every signal's current value (low bits) with its width —
    /// the per-cycle data the VCD writer and console tracer consume. Order:
    /// leaves, then registers, then combinational signals (settled now).
    ///
    /// Returns `Bits` (not a raw `u128`) so a signal wider than 128 bits can
    /// be snapshotted without panicking — `Frame.values`' own element type
    /// (`run.rs`, Task 8) and `Val::bits_masked`'s "both `Small` and `Wide`"
    /// contract, mirroring `Sim::peek` immediately above.
    pub fn snapshot(&self) -> Result<Vec<(String, value::Bits, Width)>, Box<Diag>> {
        let mut out = Vec::new();
        for (name, v) in &self.leaves {
            out.push((name.clone(), v.bits_masked(), self.widths[name]));
        }
        for (name, v) in &self.regs {
            out.push((name.clone(), v.bits_masked(), self.widths[name]));
        }
        let mut env = self.comb_env();
        for name in self.design.comb.keys().chain(&self.design.unknown_signals) {
            let v = env
                .signal(name)
                .map_err(|msg| Box::new(Diag::new(mimz_core::span::Span::default(), msg)))?;
            let w = self.widths.get(name).copied().unwrap_or(Width {
                bits: v.width,
                signed: v.signed,
            });
            out.push((name.clone(), v.bits_masked(), w));
        }
        Ok(out)
    }

    /// Evaluate an expression against the current state — settling the
    /// combinational layer on demand. The test harness (B6) uses this for
    /// `expect`/`if` conditions, input drives, and `tick` counts.
    pub(super) fn eval(&self, e: &Expr) -> Result<Val, Box<Diag>> {
        value::eval(&mut self.comb_env(), e)
    }

    /// A combinational resolver over the current state: registers and leaves are
    /// known leaf values; wires/outputs resolve through their drivers.
    fn comb_env(&self) -> CombEnv<'_> {
        let mut known = self.leaves.clone();
        known.extend(self.regs.iter().map(|(k, v)| (k.clone(), v.clone())));
        CombEnv {
            consts: Cow::Borrowed(&self.design.consts),
            loop_vars: BTreeSet::new(),
            file_consts: &self.design.consts,
            hidden: BTreeMap::new(),
            known,
            comb: &self.design.comb,
            widths: &self.widths,
            memo: BTreeMap::new(),
            stack: Vec::new(),
            mem_cells: &self.mems,
            mem_meta: &self.mem_meta,
            funcs: &self.design.funcs,
            unknown: &self.design.unknown_signals,
        }
    }
}

/// The bit a single-bit write lands on: a constant index must be inside the
/// register, a runtime one past the end writes nothing (as in Verilog).
fn bit_position<R: value::Resolver>(
    env: &mut R,
    index: &mimz_core::ast::Expr,
    width: u32,
) -> Result<Option<u32>, Box<Diag>> {
    if let Ok(n) = value::const_eval(index, env.ints()) {
        return value::checked_index(n, width, "bit index", index.span).map(Some);
    }
    let n = value::eval(env, index)?.bits_small_or_zero();
    Ok((n < u128::from(width)).then_some(n as u32))
}

/// Interpret a sequential body, writing register next-values into `next`. RHS
/// expressions read `env` (the *current* state), so non-blocking semantics hold;
/// the one exception is BUG-8's bit/slice writes, which read a pending value
/// back out of `next` so same-cycle disjoint patches chain. Last assignment on
/// the taken path wins.
fn run_seq(
    env: &mut CombEnv,
    body: &[SeqStmt],
    next: &mut BTreeMap<String, Val>,
    next_mems: &mut BTreeMap<(String, u128), Val>,
    widths: &BTreeMap<String, Width>,
    cover_hits: &mut BTreeMap<usize, u64>,
) -> Result<(), Box<Diag>> {
    // D-DEFAULT-3: defaults first so conditional assigns override them
    for s in body {
        if let SeqStmt::Default { name, val, .. } = s {
            // `<<` self-determines its own (grown) width now (BUG-30,
            // `docs/audit/bugs.md`) — `remask_to_width` below still
            // reconciles the result against the declared width.
            let v = value::eval(env, val)?;
            let w = widths.get(&name.name).copied().unwrap_or(Width {
                bits: v.width,
                signed: v.signed,
            });
            next.insert(name.name.clone(), remask_to_width(v, w.bits, w.signed));
        }
    }
    for s in body {
        match s {
            SeqStmt::Assign { lhs, rhs } => {
                match &lhs.index {
                    // Whole-register update.
                    None => {
                        // `<<` self-determines its own (grown) width now
                        // (BUG-30, `docs/audit/bugs.md`).
                        let v = value::eval(env, rhs)?;
                        let w = widths.get(&lhs.base.name).copied().unwrap_or(Width {
                            bits: v.width,
                            signed: v.signed,
                        });
                        next.insert(lhs.base.name.clone(), remask_to_width(v, w.bits, w.signed));
                    }
                    // Memory cell write `m[addr] <- v`. The address reads the
                    // CURRENT state (`env`); the write lands in `next_mems`, so
                    // a same-cycle read of the cell still sees the old value.
                    Some((addr_expr, None)) if env.is_mem(&lhs.base.name) => {
                        let info = env.mem_info(&lhs.base.name);
                        let addr = value::eval(env, addr_expr)?.bits_small_or_zero();
                        let v = value::eval(env, rhs)?;
                        // A write past the end is dropped (matches Verilog).
                        if let Some(info) = info
                            && addr < info.depth
                        {
                            next_mems.insert(
                                (lhs.base.name.clone(), addr),
                                remask_to_width(v, info.width.bits, info.width.signed),
                            );
                        }
                    }
                    // Bit-indexed (`reg[i] <- v`) or slice-indexed
                    // (`reg[hi:lo] <- v`) write into a plain register — BUG-8.
                    // Slice bounds are compile-time constants; a single-bit
                    // index may be a signal (`bit_position`).
                    // The base value is the CURRENT register state, chained
                    // through `next` if an earlier statement this same cycle
                    // already patched a disjoint bit/slice of it (so two
                    // `reg[i] <- ..`/`reg[j] <- ..` writes in one `on` block
                    // combine, rather than the second clobbering the first).
                    Some((idx_or_hi, lo)) => {
                        let base = match next.get(&lhs.base.name) {
                            Some(v) => v.clone(),
                            None => env.signal(&lhs.base.name).map_err(|msg| {
                                Box::new(Diag::new(lhs.base.span, msg).with_code("S0201"))
                            })?,
                        };
                        let v = value::eval(env, rhs)?;
                        // Dispatch on `base.width`, not `base.is_wide()` (the
                        // narrow-path raw `u128` shifts below panic — "attempt
                        // to shift left with overflow" — for any bit index/lo
                        // bound >= 128, which is reachable for any register
                        // wider than 128 bits regardless of its CURRENT
                        // representation).
                        let result = if base.width <= 128 {
                            let bits = match lo {
                                None => {
                                    let Some(i) = bit_position(env, idx_or_hi, base.width)? else {
                                        continue; // past the end: no write
                                    };
                                    (base.masked() & !(1u128 << i)) | (v.lsb() << i)
                                }
                                Some(lo_expr) => {
                                    let hi = value::checked_index(
                                        value::const_eval(idx_or_hi, env.ints())?,
                                        base.width,
                                        "slice high bound",
                                        idx_or_hi.span,
                                    )?;
                                    let lo = value::checked_index(
                                        value::const_eval(lo_expr, env.ints())?,
                                        base.width,
                                        "slice low bound",
                                        lo_expr.span,
                                    )?;
                                    if hi < lo {
                                        return Err(Box::new(
                                            Diag::new(
                                                idx_or_hi.span.join(lo_expr.span),
                                                "slice bounds reversed (write `[hi:lo]`, msb first)",
                                            )
                                            .with_code("S0136"),
                                        ));
                                    }
                                    let w = hi - lo + 1;
                                    let clear = value::mask(w) << lo;
                                    (base.masked() & !clear) | ((v.masked() & value::mask(w)) << lo)
                                }
                            };
                            Val::new(bits, base.width, base.signed)
                        } else {
                            let base_limbs = base.to_limbs();
                            let limbs = match lo {
                                None => {
                                    let Some(i) = bit_position(env, idx_or_hi, base.width)? else {
                                        continue; // past the end: no write
                                    };
                                    let bit_mask =
                                        wide::shl(&wide::from_u128(1, base.width), i, base.width);
                                    let cleared = wide::bitand(&base_limbs, &wide::not(&bit_mask));
                                    let v_shifted = wide::shl(
                                        &wide::from_u128(v.lsb(), base.width),
                                        i,
                                        base.width,
                                    );
                                    wide::bitor(&cleared, &v_shifted)
                                }
                                Some(lo_expr) => {
                                    let hi = value::checked_index(
                                        value::const_eval(idx_or_hi, env.ints())?,
                                        base.width,
                                        "slice high bound",
                                        idx_or_hi.span,
                                    )?;
                                    let lo = value::checked_index(
                                        value::const_eval(lo_expr, env.ints())?,
                                        base.width,
                                        "slice low bound",
                                        lo_expr.span,
                                    )?;
                                    if hi < lo {
                                        return Err(Box::new(
                                            Diag::new(
                                                idx_or_hi.span.join(lo_expr.span),
                                                "slice bounds reversed (write `[hi:lo]`, msb first)",
                                            )
                                            .with_code("S0136"),
                                        ));
                                    }
                                    let w = hi - lo + 1;
                                    // An exact w-bit all-ones mask, zero-extended
                                    // to base.width then shifted into place —
                                    // the limb analogue of `mask(w) << lo`.
                                    let mut ones_w = vec![u64::MAX; wide::limb_count(w)];
                                    wide::mask_to_width(&mut ones_w, w);
                                    let clear_mask = wide::shl(
                                        &wide::extend(&ones_w, w, base.width, false),
                                        lo,
                                        base.width,
                                    );
                                    let cleared =
                                        wide::bitand(&base_limbs, &wide::not(&clear_mask));
                                    // `v`'s raw bits reinterpreted (not sign-
                                    // extended) at width `w`, matching the
                                    // narrow path's `v.masked() & mask(w)`.
                                    let mut v_limbs = v.to_limbs();
                                    v_limbs.resize(wide::limb_count(w), 0);
                                    wide::mask_to_width(&mut v_limbs, w);
                                    let v_shifted = wide::shl(
                                        &wide::extend(&v_limbs, w, base.width, false),
                                        lo,
                                        base.width,
                                    );
                                    wide::bitor(&cleared, &v_shifted)
                                }
                            };
                            Val::new_wide(limbs, base.width, base.signed)
                        };
                        next.insert(lhs.base.name.clone(), result);
                    }
                }
            }
            SeqStmt::If { cond, then, els } => {
                if value::eval(env, cond)?.lsb() == 1 {
                    run_seq(env, then, next, next_mems, widths, cover_hits)?;
                } else if let Some(e) = els {
                    run_seq(env, e, next, next_mems, widths, cover_hits)?;
                }
            }
            SeqStmt::Default { .. } => {} // already processed above
            SeqStmt::Loop {
                var,
                lo,
                hi,
                body,
                span,
            } => {
                // Constants, and signed: `value::eval` would drop the sign.
                let lo_v = value::const_eval(lo, env.ints())?;
                let hi_v = value::const_eval(hi, env.ints())?;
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
                // unrolled Verilog (BUG-197): a value in `known`, and an
                // integer in `consts` for widths and slice bounds. What had
                // the name before is restored afterwards.
                let name = &var.name;
                let known = env.known.get(name).cloned();
                let int = env.consts.get(name).copied();
                let nested = !env.loop_vars.insert(name.clone());
                if !nested {
                    env.hidden.insert(name.clone(), known.clone());
                }
                let mut i = lo_v;
                while i < hi_v {
                    env.known.insert(name.clone(), Val::from_int(i));
                    env.consts.to_mut().insert(name.clone(), i);
                    run_seq(env, body, next, next_mems, widths, cover_hits)?;
                    i += 1;
                }
                match known {
                    Some(v) => env.known.insert(name.clone(), v),
                    None => env.known.remove(name),
                };
                match int {
                    Some(v) => env.consts.to_mut().insert(name.clone(), v),
                    None => env.consts.to_mut().remove(name),
                };
                if !nested {
                    env.loop_vars.remove(name);
                    env.hidden.remove(name);
                }
            }
            // Unreachable: every `SeqStmt::ForEach` in an `on`-block body is
            // lowered before `run_seq` ever runs — see `elaborate/module.rs`'s
            // `elaborate_module`'s `ModuleItem::On` arm.
            SeqStmt::ForEach { .. } => unreachable!(
                "ForEach is lowered before Rw::seq/assigns/run_seq ever run — see elaborate_module's ModuleItem::On arm"
            ),
            SeqStmt::Assert(a) => {
                if value::eval(env, &a.cond)?.lsb() != 1 {
                    return Err(Box::new(assert_failed_diag(a)));
                }
            }
            SeqStmt::Cover(c) => {
                if value::eval(env, &c.cond)?.lsb() == 1 {
                    *cover_hits.entry(c.span.start).or_insert(0) += 1;
                }
            }
            // Unreachable: the kernel runs on a strict-parsed tree, which
            // carries no `Error` placeholder.
            SeqStmt::Error(_) => {}
        }
    }
    Ok(())
}

/// Build the `S0501` diagnostic for a failed `assert` — GAP-6. `a.msg`
/// falls back to `None` (the caller renders `a.cond`'s own text instead)
/// exactly the way the emitter's default message does
/// (`emit_verilog/module/mod.rs`/`seq.rs`).
fn assert_failed_diag(a: &AssertStmt) -> Diag {
    let msg = match &a.msg {
        Some(m) => format!("assertion failed: {m}"),
        None => "assertion failed".to_string(),
    };
    Diag::new(a.span, msg).with_code("S0501")
}

/// One `cover`'s reporting shape — paired with its final hit count.
/// Produced by [`cover_report`], consumed by `mimz test`/`mimz sim`/the
/// playground (Task 10) to print the end-of-run summary.
#[derive(Clone, Debug)]
pub struct CoverHit {
    /// The user-given label, if any — `None` means the caller should fall
    /// back to `span`'s own source location.
    pub label: Option<String>,
    /// Source span of the `cover(...)` statement.
    pub span: Span,
    /// How many times `cond` was true across the whole run.
    pub hits: u64,
}

/// Every `cover` in `design` — module-item form (`design.covers` directly)
/// plus `on`-block form (recursed through every `Process.body`) — paired
/// with its final hit count from `hit_counts` (0 if the map has no entry,
/// meaning it was evaluated but never true, or never evaluated at all).
/// GAP-6 follow-up.
pub fn cover_report(design: &Design, hit_counts: &BTreeMap<usize, u64>) -> Vec<CoverHit> {
    let mut out: Vec<CoverHit> = design
        .covers
        .iter()
        .map(|c| CoverHit {
            label: c.label.clone(),
            span: c.span,
            hits: hit_counts.get(&c.span.start).copied().unwrap_or(0),
        })
        .collect();
    for proc in &design.procs {
        collect_seq_cover_hits(&proc.body, hit_counts, &mut out);
    }
    out
}

fn collect_seq_cover_hits(
    stmts: &[SeqStmt],
    hit_counts: &BTreeMap<usize, u64>,
    out: &mut Vec<CoverHit>,
) {
    for s in stmts {
        match s {
            SeqStmt::Cover(c) => out.push(CoverHit {
                label: c.label.clone(),
                span: c.span,
                hits: hit_counts.get(&c.span.start).copied().unwrap_or(0),
            }),
            SeqStmt::If { then, els, .. } => {
                collect_seq_cover_hits(then, hit_counts, out);
                if let Some(e) = els {
                    collect_seq_cover_hits(e, hit_counts, out);
                }
            }
            SeqStmt::Loop { body, .. } => collect_seq_cover_hits(body, hit_counts, out),
            SeqStmt::ForEach { .. } => unreachable!(
                "ForEach is lowered before run_seq ever runs — see elaborate_module's ModuleItem::On arm"
            ),
            _ => {}
        }
    }
}

/// Resolver over a frozen state: `known` (regs + leaves) are leaf values;
/// combinational signals resolve through `comb` (memoized, cycle-detected).
struct CombEnv<'a> {
    /// Owned only inside a `loop`, which adds its variable.
    consts: Cow<'a, BTreeMap<String, i128>>,
    /// The variables of the enclosing `loop`s: constants, whatever else
    /// has their name.
    loop_vars: BTreeSet<String>,
    /// The constants outside every loop, which drivers are read with.
    file_consts: &'a BTreeMap<String, i128>,
    /// For each loop variable, the value its name had before the loop.
    hidden: BTreeMap<String, Option<Val>>,
    known: BTreeMap<String, Val>,
    comb: &'a BTreeMap<String, Expr>,
    widths: &'a BTreeMap<String, Width>,
    memo: BTreeMap<String, Val>,
    stack: Vec<String>,
    mem_cells: &'a BTreeMap<(String, u128), Val>,
    mem_meta: &'a BTreeMap<String, MemInfo>,
    funcs: &'a HashMap<String, FuncDecl>,
    /// Driverless-by-design signals (extern-instance outputs in `warn`
    /// `SimMode`) — resolved straight to `Val::unknown`, checked before
    /// `comb` since these names have no entry there. See
    /// `elaborate::Design::unknown_signals`.
    unknown: &'a HashSet<String>,
}

impl CombEnv<'_> {
    /// Metadata of memory `name`, if it is one (cloned — `init` may be an
    /// arbitrary-width `ConstVal`, no longer `Copy` — so the caller is free
    /// of the borrow afterward).
    fn mem_info(&self, name: &str) -> Option<MemInfo> {
        self.mem_meta.get(name).cloned()
    }

    /// Evaluate a driver as the module wrote it. A `loop` variable is only in
    /// scope inside its loop, so it must not reach a wire read from there.
    fn eval_outside_loops(&mut self, driver: &Expr) -> Result<Val, Box<Diag>> {
        if self.loop_vars.is_empty() {
            return value::eval(self, driver);
        }
        let consts = std::mem::replace(&mut self.consts, Cow::Borrowed(self.file_consts));
        let loop_vars = std::mem::take(&mut self.loop_vars);
        let hidden = std::mem::take(&mut self.hidden);
        let mut inside = Vec::new();
        for (name, before) in &hidden {
            inside.push((name.clone(), self.known.remove(name)));
            if let Some(v) = before {
                self.known.insert(name.clone(), v.clone());
            }
        }
        let result = value::eval(self, driver);
        for (name, value) in inside {
            match value {
                Some(v) => self.known.insert(name, v),
                None => self.known.remove(&name),
            };
        }
        self.consts = consts;
        self.loop_vars = loop_vars;
        self.hidden = hidden;
        result
    }
}

impl Resolver for CombEnv<'_> {
    /// A signal may share a file `const`'s name, and then it is not one.
    fn is_constant(&self, name: &str) -> bool {
        self.loop_vars.contains(name)
            || self.ints().contains_key(name)
                && !self.widths.contains_key(name)
                && !self.known.contains_key(name)
                && !self.comb.contains_key(name)
    }
    fn is_mem(&self, name: &str) -> bool {
        self.mem_meta.contains_key(name)
    }

    fn mem_read(&mut self, name: &str, addr: u128) -> Result<Val, String> {
        let info = self
            .mem_meta
            .get(name)
            .ok_or_else(|| format!("`{name}` is not a memory"))?;
        // An unwritten or out-of-range cell reads the memory's init value.
        Ok(self
            .mem_cells
            .get(&(name.to_string(), addr))
            .cloned()
            .unwrap_or_else(|| {
                value::from_const_at_width(&info.init, info.width.bits, info.width.signed)
            }))
    }

    fn signal(&mut self, name: &str) -> Result<Val, String> {
        if let Some(v) = self.known.get(name) {
            return Ok(v.clone());
        }
        if let Some(v) = self.memo.get(name) {
            return Ok(v.clone());
        }
        if self.unknown.contains(name) {
            // Extern-instance output in `warn` mode: no driver by design.
            let w = self.widths.get(name).copied().unwrap_or(Width {
                bits: 1,
                signed: false,
            });
            let v = Val::unknown(w.bits, w.signed);
            self.memo.insert(name.to_string(), v.clone());
            return Ok(v);
        }
        if let Some(driver) = self.comb.get(name) {
            if self.stack.iter().any(|n| n == name) {
                // BUG-27: reuses `S0238` (`sim/comb.rs`'s own combinational-
                // cycle code — structurally the same condition, just
                // checked here in the real multi-module simulator's
                // per-cycle resolver) via the same bridge `eval`'s
                // `Ident` arm recovers.
                return Err(crate::sim::diag::bridge_code(
                    "S0238",
                    format!(
                        "combinational cycle through `{name}` — feedback must pass through a register"
                    ),
                ));
            }
            self.stack.push(name.to_string());
            // `<<` self-determines its own (grown) width now (BUG-30,
            // `docs/audit/bugs.md`).
            let v = self.eval_outside_loops(driver).map_err(|e| e.msg)?;
            self.stack.pop();
            let v = match self.widths.get(name) {
                // `Val::new` always clears `unknown` — re-widthing a driver's
                // result must not silently launder an extern-fed taint away
                // (BUG found by Task 8: `ok = u.locked` re-masked to `ok`'s
                // declared width here and lost `unknown` in the process).
                Some(w) => {
                    let unknown = v.unknown;
                    Val {
                        unknown,
                        ..remask_to_width(v, w.bits, w.signed)
                    }
                }
                None => v,
            };
            self.memo.insert(name.to_string(), v.clone());
            return Ok(v);
        }
        if let Some(i) = self.consts.get(name) {
            return Ok(Val::from_int(*i));
        }
        Err(format!("unknown signal `{name}`"))
    }
    fn ints(&self) -> &BTreeMap<String, i128> {
        &self.consts
    }
    fn funcs(&self) -> Option<&HashMap<String, FuncDecl>> {
        Some(self.funcs)
    }
}

#[cfg(test)]
mod tests {
    use super::value::Bits;
    use super::*;
    use crate::sim::elaborate::{SimMode, elaborate, elaborate_with_mode};
    use mimz_core::ast::ExprKind;

    fn sim(src: &str) -> Sim {
        let f =
            mimz_core::parser::parse(mimz_core::lexer::lex(src).expect("lexes")).expect("parses");
        Sim::new(elaborate(&f, None, &BTreeMap::new()).expect("elaborates"))
    }

    /// As [`sim`], for a file with several modules: build `top`.
    fn sim_module(src: &str, top: &str) -> Sim {
        let f =
            mimz_core::parser::parse(mimz_core::lexer::lex(src).expect("lexes")).expect("parses");
        Sim::new(elaborate(&f, Some(top), &BTreeMap::new()).expect("elaborates"))
    }

    #[test]
    fn a_clocked_assert_that_fires_stops_the_tick_with_s0501() {
        let mut k = sim(
            "module M {\n  clock clk\n  out y: bit\n  reg r: bit = 0\n  \
             on rise(clk) {\n    assert(r == 0)\n    r <- 1\n  }\n  y = r\n}\n",
        );
        k.tick("clk")
            .expect("first tick: r is still 0, assert holds");
        let err = k
            .tick("clk")
            .expect_err("second tick: r is 1, assert must fire");
        assert_eq!(err.code, Some("S0501"));
    }

    #[test]
    fn a_clocked_assert_that_never_fires_never_fails() {
        let mut k = sim(
            "module M {\n  clock clk\n  out y: bit\n  reg r: bit = 0\n  \
             on rise(clk) {\n    assert(r == r)\n    r <- 1\n  }\n  y = r\n}\n",
        );
        for _ in 0..5 {
            k.tick("clk").expect("assert(r == r) can never fire");
        }
    }

    #[test]
    fn a_clocked_cover_tallies_one_hit_per_true_edge() {
        let mut k = sim(
            "module M {\n  clock clk\n  out y: bit\n  reg r: bit = 0\n  \
             on rise(clk) {\n    cover(r == 0)\n    r <- 1\n  }\n  y = r\n}\n",
        );
        k.tick("clk").expect("first tick: r is 0, cover hits");
        k.tick("clk")
            .expect("second tick: r is 1, cover doesn't hit");
        let hits: u64 = k.cover_hits().values().sum();
        assert_eq!(hits, 1, "cover(r == 0) must have hit exactly once");
    }

    #[test]
    fn a_comb_cover_tallies_once_per_settle() {
        let mut k = sim("module M {\n  in a: bit\n  out y: bit\n  cover(a)\n  y = a\n}\n");
        k.tally_comb_covers().expect("tallies");
        k.tally_comb_covers().expect("tallies again");
        let hits: u64 = k.cover_hits().values().sum();
        assert_eq!(hits, 0, "a starts at 0 — cover(a) must not have hit yet");
    }

    const EXTERN_PLL_SRC: &str = "extern module Pll {\n  in clk_in: bit\n  out locked: bit\n}\n\
        module M {\n  clock sysclk\n  out ok: bit\n  \
        let u = Pll() { clk_in: sysclk, locked: ok }\n  \
        ok = u.locked\n}\n";

    #[test]
    fn extern_instance_output_is_unknown_tainted_in_warn_mode() {
        let f = mimz_core::parser::parse(mimz_core::lexer::lex(EXTERN_PLL_SRC).expect("lexes"))
            .expect("parses");
        let design = elaborate_with_mode(&f, None, &BTreeMap::new(), SimMode::Warn)
            .expect("warn mode elaborates without error — the design just runs with X outputs");
        let s = Sim::new(design);
        let ok = Expr {
            kind: ExprKind::Ident("ok".to_string()),
            span: mimz_core::span::Span::new(0, 0),
        };
        let v = s
            .eval(&ok)
            .expect("reading an extern-fed signal in warn mode must not error");
        assert!(
            v.unknown,
            "`ok` is driven by `u.locked` (an extern output) — it must read as unknown-tainted"
        );
    }

    #[test]
    fn extern_instance_is_a_hard_error_in_strict_mode() {
        let f = mimz_core::parser::parse(mimz_core::lexer::lex(EXTERN_PLL_SRC).expect("lexes"))
            .expect("parses");
        let err = elaborate_with_mode(&f, None, &BTreeMap::new(), SimMode::Strict)
            .expect_err("strict mode must reject an extern instance before any cycle runs");
        assert!(
            err.msg.contains('u'),
            "error should name the instance: {}",
            err.msg
        );
        assert!(
            err.msg.contains("Pll"),
            "error should name the extern module: {}",
            err.msg
        );
    }

    #[test]
    fn extern_taint_survives_one_level_of_real_module_nesting() {
        // C wraps an extern Pll instance and re-exposes its unknown-tainted
        // output as C's own output port; Top instantiates C (not the extern
        // directly). `flatten_instance`'s child->parent copy loop used to only
        // copy a child wire/output that has a `comb` driver, silently dropping
        // the driverless (extern-tainted) `u_locked` wire when C was flattened
        // into Top — leaving `c_c_out`'s driver expression referencing a wire
        // that was never declared or marked unknown in Top's own Design, which
        // then blew up at read time with "unknown signal `c_u_locked`" instead
        // of just reading as X like the direct (one-level) case does.
        const SRC: &str = "extern module Pll {\n  in clk_in: bit\n  out locked: bit\n}\n\
            module C {\n  clock sysclk\n  out c_out: bit\n  \
            let u = Pll() { clk_in: sysclk, locked: c_out }\n  \
            c_out = u.locked\n}\n\
            module Top {\n  clock sysclk\n  out final_out: bit\n  \
            let c = C() { sysclk: sysclk, c_out: final_out }\n  \
            final_out = c.c_out\n}\n";
        let f =
            mimz_core::parser::parse(mimz_core::lexer::lex(SRC).expect("lexes")).expect("parses");
        let design = elaborate_with_mode(&f, Some("Top"), &BTreeMap::new(), SimMode::Warn)
            .expect("warn mode elaborates a nested extern-tainted design without error");
        let s = Sim::new(design);
        let final_out = Expr {
            kind: ExprKind::Ident("final_out".to_string()),
            span: mimz_core::span::Span::new(0, 0),
        };
        let v = s.eval(&final_out).expect(
            "reading a signal fed by an extern output through one level of real-module \
             nesting must not error with \"unknown signal\" — it must just read as X",
        );
        assert!(
            v.unknown,
            "`final_out` is fed by `C`'s `c_out`, itself fed by extern `Pll.locked` — it \
             must read as unknown-tainted"
        );
    }

    const COUNTER: &str = "module Counter(WIDTH: int = 8) {\n  \
        clock clk\n  reset rst\n  out count: bits[WIDTH]\n  \
        reg value: bits[WIDTH] = 0\n  on rise(clk) { value <- value +% 1 }\n  \
        count = value\n}\n";

    #[test]
    fn counter_counts_and_resets() {
        let mut s = sim(COUNTER);
        // A reset cycle holds the register at 0.
        s.set("rst", Bits::Small(1)).unwrap();
        s.tick("clk").unwrap();
        assert_eq!(s.peek("count").unwrap(), Bits::Small(0));
        // Then it counts up each rising edge.
        s.set("rst", Bits::Small(0)).unwrap();
        s.tick("clk").unwrap();
        assert_eq!(s.peek("count").unwrap(), Bits::Small(1));
        s.tick("clk").unwrap();
        assert_eq!(s.peek("value").unwrap(), Bits::Small(2));
        s.tick("clk").unwrap();
        assert_eq!(s.peek("count").unwrap(), Bits::Small(3));
        // Asserting reset forces it back to 0.
        s.set("rst", Bits::Small(1)).unwrap();
        s.tick("clk").unwrap();
        assert_eq!(s.peek("count").unwrap(), Bits::Small(0));
    }

    /// BUG-79: two resets in one design. The child is wired to `sys_rst`, so
    /// the parent's own `rst` must NOT clear the child's register.
    const TWO_RESETS: &str = "module Child {\n  clock clk\n  async reset rst\n  in d: bits[4]\n  out q: bits[4]\n  reg r: bits[4] = 5\n  on rise(clk) {\n    r <- d\n  }\n  q = r\n}\nmodule Top {\n  clock clk\n  reset rst\n  async reset sys_rst\n  in d: bits[4]\n  out q: bits[4]\n  let c = Child() { d: d, rst: sys_rst }\n  q = c.q\n}\n";

    #[test]
    fn a_parent_reset_does_not_clear_a_child_wired_to_another_reset() {
        let mut s = sim_module(TWO_RESETS, "Top");
        s.set("sys_rst", Bits::Small(0)).unwrap();
        s.set("rst", Bits::Small(1)).unwrap();
        s.set("d", Bits::Small(9)).unwrap();
        s.tick("clk").unwrap();
        assert_eq!(s.peek("q").unwrap(), Bits::Small(9));
    }

    #[test]
    fn a_childs_own_reset_still_clears_it() {
        let mut s = sim_module(TWO_RESETS, "Top");
        s.set("sys_rst", Bits::Small(1)).unwrap();
        s.set("rst", Bits::Small(0)).unwrap();
        s.set("d", Bits::Small(9)).unwrap();
        s.tick("clk").unwrap();
        assert_eq!(s.peek("q").unwrap(), Bits::Small(5));
    }

    #[test]
    fn an_async_reset_clears_without_a_clock_edge_bug_159() {
        let mut s = sim_module(TWO_RESETS, "Child");
        s.set("d", Bits::Small(9)).unwrap();
        s.tick("clk").unwrap();
        s.set("rst", Bits::Small(1)).unwrap();
        assert_eq!(s.peek("q").unwrap(), Bits::Small(5));
    }

    /// BUG-104: a signal may carry a file `const`'s name; it is still a signal.
    #[test]
    fn a_signal_shadowing_a_file_const_is_not_folded() {
        let mut s = sim(
            "const K: int = 3\nmodule M {\n  in K: bits[8]\n  out o: bits[9]\n  o = K - 1\n}\n",
        );
        s.set("K", Bits::Small(50)).unwrap();
        assert_eq!(s.peek("o").unwrap(), Bits::Small(49));
    }

    /// BUG-77: a literal branch of an `if`/`match` is sized to its widest
    /// sibling, so the `~` around it flips all eight bits, as Verilog does.
    #[test]
    fn a_literal_if_branch_takes_its_siblings_width_under_not() {
        let mut s = sim(
            "module Probe(K: int = 0) {\n  in a: bits[8]\n  out n: bits[8]\n  n = ~(if K == 0 { 0 } else { a })\n}\n",
        );
        s.set("a", Bits::Small(5)).unwrap();
        assert_eq!(s.peek("n").unwrap(), Bits::Small(0xFF));
    }

    #[test]
    fn a_literal_if_branch_is_widened_whichever_way_a_runtime_condition_goes() {
        // The condition is a signal, so either branch can be taken at run time.
        let mut s = sim(
            "module Probe {\n  in c: bit\n  in a: bits[8]\n  out n: bits[8]\n  n = ~(if c { 0 } else { a })\n}\n",
        );
        s.set("a", Bits::Small(5)).unwrap();
        s.set("c", Bits::Small(1)).unwrap();
        assert_eq!(s.peek("n").unwrap(), Bits::Small(0xFF));
        s.set("c", Bits::Small(0)).unwrap();
        assert_eq!(s.peek("n").unwrap(), Bits::Small(0xFA));
    }

    #[test]
    fn a_literal_match_arm_takes_its_siblings_width_under_not() {
        let mut s = sim(
            "module Probe {\n  in sel: bits[2]\n  in a: bits[8]\n  out n: bits[8]\n  n = ~(match sel {\n    0 => 0\n    _ => a\n  })\n}\n",
        );
        s.set("a", Bits::Small(5)).unwrap();
        s.set("sel", Bits::Small(0)).unwrap();
        assert_eq!(s.peek("n").unwrap(), Bits::Small(0xFF));
    }

    #[test]
    fn dual_edge_negedge_reg_captures_posedge_within_a_period() {
        // a (posedge) <- d; b (negedge) <- a. The rise-then-fall tick lets the
        // negedge `b` see the NEW `a` in the same period — matching Verilog (the
        // `dual_edge` example proves this bit-for-bit vs Icarus).
        let mut s = sim(
            "module M {\n  clock clk\n  reset rst\n  in d: bits[8]\n  out q: bits[8]\n  reg a: bits[8] = 0\n  reg b: bits[8] = 0\n  on rise(clk) { a <- d }\n  on fall(clk) { b <- a }\n  q = b\n}\n",
        );
        s.set("d", Bits::Small(5)).unwrap();
        s.set("rst", Bits::Small(0)).unwrap();
        s.tick("clk").unwrap();
        assert_eq!(s.peek("a").unwrap(), Bits::Small(5));
        assert_eq!(
            s.peek("q").unwrap(),
            Bits::Small(5),
            "negedge `b` captured the new `a`"
        );
    }

    #[test]
    fn memory_write_then_read_round_trips_a_cell() {
        let mut s = sim(
            "module RF {\n  clock clk\n  in we: bit\n  in waddr: bits[2]\n  in wdata: bits[8]\n  in raddr: bits[2]\n  out rdata: bits[8]\n  mem m: bits[8][4] = 0\n  on rise(clk) {\n    if we {\n      m[waddr] <- wdata\n    }\n  }\n  rdata = m[raddr]\n}\n",
        );
        // Every cell starts at the init value (power-on seed).
        s.set("raddr", Bits::Small(2)).unwrap();
        assert_eq!(
            s.peek("rdata").unwrap(),
            Bits::Small(0),
            "an unwritten cell reads init"
        );
        // Write 165 to cell 2, then read it back.
        s.set("we", Bits::Small(1)).unwrap();
        s.set("waddr", Bits::Small(2)).unwrap();
        s.set("wdata", Bits::Small(165)).unwrap();
        s.tick("clk").unwrap();
        assert_eq!(
            s.peek("rdata").unwrap(),
            Bits::Small(165),
            "cell 2 holds the written value"
        );
        // A different, never-written cell still reads init.
        s.set("raddr", Bits::Small(1)).unwrap();
        assert_eq!(
            s.peek("rdata").unwrap(),
            Bits::Small(0),
            "cell 1 was never written"
        );
    }

    #[test]
    fn bit_indexed_register_write_sets_one_bit() {
        // BUG-8 regression: `shift[i] <- v` on a plain register used to
        // error ("assigning a slice/bit of ... is not supported by the
        // simulator yet"). `i` must be a compile-time constant for a plain
        // (non-array/mem) signal, same as the read path.
        let mut s = sim(
            "module M {\n  clock clk\n  reset rst\n  in v: bit\n  out y: bits[4]\n  \
             reg shift: bits[4] = 0\n  on rise(clk) { shift[2] <- v }\n  y = shift\n}\n",
        );
        s.set("rst", Bits::Small(0)).unwrap();
        s.set("v", Bits::Small(1)).unwrap();
        s.tick("clk").unwrap();
        assert_eq!(
            s.peek("y").unwrap(),
            Bits::Small(0b0100),
            "bit 2 set, others untouched"
        );
    }

    #[test]
    fn slice_indexed_register_write_sets_a_range() {
        let mut s = sim(
            "module M {\n  clock clk\n  reset rst\n  in v: bits[2]\n  out y: bits[4]\n  \
             reg r: bits[4] = 0b1001\n  on rise(clk) { r[2:1] <- v }\n  y = r\n}\n",
        );
        s.set("rst", Bits::Small(0)).unwrap();
        s.set("v", Bits::Small(0b11)).unwrap();
        s.tick("clk").unwrap();
        assert_eq!(
            s.peek("y").unwrap(),
            Bits::Small(0b1111),
            "bits [2:1] replaced, bits 3 and 0 kept from the reset value"
        );
    }

    #[test]
    fn disjoint_bit_indexed_writes_in_one_on_block_combine() {
        // Two separate `reg[i] <- v` statements to disjoint bits of the
        // SAME register in one `on` block must both take effect — the
        // second must see the first's already-patched value (via `next`),
        // not clobber it by re-reading the stale pre-cycle `env` value.
        let mut s = sim(
            "module M {\n  clock clk\n  reset rst\n  in a: bit\n  in b: bit\n  out y: bits[2]\n  \
             reg r: bits[2] = 0\n  on rise(clk) {\n    r[0] <- a\n    r[1] <- b\n  }\n  y = r\n}\n",
        );
        s.set("rst", Bits::Small(0)).unwrap();
        s.set("a", Bits::Small(1)).unwrap();
        s.set("b", Bits::Small(1)).unwrap();
        s.tick("clk").unwrap();
        assert_eq!(s.peek("y").unwrap(), Bits::Small(0b11));
    }

    #[test]
    fn regs_init_to_their_reset_value() {
        // Before any tick, a reg holds its (non-zero) reset value.
        let s = sim("module R {\n  clock clk\n  reset rst\n  out y: bits[8]\n  \
             reg r: bits[8] = 5\n  on rise(clk) { r <- r +% 1 }\n  y = r\n}\n");
        assert_eq!(s.peek("y").unwrap(), Bits::Small(5));
    }

    #[test]
    fn wraps_at_declared_width() {
        let mut s = sim("module W {\n  clock clk\n  reset rst\n  out y: bits[2]\n  \
             reg r: bits[2] = 0\n  on rise(clk) { r <- r +% 1 }\n  y = r\n}\n");
        s.set("rst", Bits::Small(0)).unwrap();
        for _ in 0..3 {
            s.tick("clk").unwrap(); // 1, 2, 3
        }
        assert_eq!(s.peek("y").unwrap(), Bits::Small(3));
        s.tick("clk").unwrap(); // 3 +% 1 wraps to 0 in bits[2]
        assert_eq!(s.peek("y").unwrap(), Bits::Small(0));
    }

    #[test]
    fn two_phase_commit_swaps_registers() {
        // `a <- b; b <- a` must SWAP (non-blocking), not collapse both to b.
        let mut s = sim(
            "module Swap {\n  clock clk\n  reset rst\n  out oa: bits[8]\n  out ob: bits[8]\n  \
             reg a: bits[8] = 1\n  reg b: bits[8] = 2\n  \
             on rise(clk) {\n    a <- b\n    b <- a\n  }\n  oa = a\n  ob = b\n}\n",
        );
        s.set("rst", Bits::Small(0)).unwrap();
        s.tick("clk").unwrap();
        assert_eq!(s.peek("oa").unwrap(), Bits::Small(2)); // a took the OLD b
        assert_eq!(s.peek("ob").unwrap(), Bits::Small(1)); // b took the OLD a, not the new a
    }

    #[test]
    fn statement_if_picks_the_next_value() {
        let mut s = sim(
            "module C {\n  clock clk\n  reset rst\n  in up: bit\n  out y: bits[8]\n  \
             reg r: bits[8] = 0\n  \
             on rise(clk) {\n    if up { r <- r +% 1 } else { r <- r -% 1 }\n  }\n  y = r\n}\n",
        );
        s.set("rst", Bits::Small(0)).unwrap();
        s.set("up", Bits::Small(1)).unwrap();
        s.tick("clk").unwrap();
        assert_eq!(s.peek("y").unwrap(), Bits::Small(1));
        s.set("up", Bits::Small(0)).unwrap();
        s.tick("clk").unwrap();
        assert_eq!(s.peek("y").unwrap(), Bits::Small(0)); // 1 -% 1
    }

    #[test]
    fn snapshot_covers_every_signal() {
        let snap = sim(COUNTER).snapshot().unwrap();
        let names: Vec<&str> = snap.iter().map(|(n, _, _)| n.as_str()).collect();
        assert!(names.contains(&"count")); // combinational output
        assert!(names.contains(&"value")); // register
        assert!(names.contains(&"clk")); // clock leaf
        assert!(names.contains(&"rst")); // reset leaf
    }

    #[test]
    fn set_rejects_a_non_leaf() {
        let mut s = sim(COUNTER);
        assert!(s.set("count", Bits::Small(1)).is_err()); // an output, not drivable
        assert!(s.set("nope", Bits::Small(1)).is_err()); // unknown
    }

    #[test]
    fn combinational_chain_propagates_in_order() {
        // y ← b ← a ← x, and b also reads reg r: a multi-level comb chain plus a
        // register input. The lazy memoized resolver must settle a, then b, then
        // y each cycle: y = ((x +% 1) +% r) +% 1 = x + r + 2.
        let mut s = sim(
            "module Chain {\n  clock clk\n  reset rst\n  in x: bits[8]\n  out y: bits[8]\n  \
             reg r: bits[8] = 0\n  wire a: bits[8] = x +% 1\n  wire b: bits[8] = a +% r\n  \
             on rise(clk) { r <- r +% 1 }\n  y = b +% 1\n}\n",
        );
        s.set("rst", Bits::Small(0)).unwrap();
        s.set("x", Bits::Small(10)).unwrap();
        assert_eq!(s.peek("y").unwrap(), Bits::Small(12)); // r = 0
        s.tick("clk").unwrap();
        assert_eq!(s.peek("y").unwrap(), Bits::Small(13)); // r = 1
        s.tick("clk").unwrap();
        assert_eq!(s.peek("y").unwrap(), Bits::Small(14)); // r = 2
    }

    #[test]
    fn on_block_loop_unrolls_at_runtime() {
        // Last unrolled copy wins (ordinary on-block last-write-wins
        // semantics, no early exit): i runs 0,1,2,3 and `acc <- i` on the
        // final iteration (i = 3) is what survives.
        let mut s = sim(
            "module M {\n  clock clk\n  reset rst\n  reg acc: bits[8] = 0\n  \
             on rise(clk) {\n    loop i: 0..4 {\n      acc <- i\n    }\n  }\n}\n",
        );
        s.set("rst", Bits::Small(0)).unwrap();
        s.tick("clk").unwrap();
        assert_eq!(s.peek("acc").unwrap(), Bits::Small(3));
    }

    #[test]
    fn on_block_loop_over_budget_errors_at_runtime() {
        let src = format!(
            "module M {{\n  clock clk\n  reset rst\n  in v0: bits[8]\n  reg acc: bits[8] = 0\n  \
             on rise(clk) {{\n    loop i: 0..{} {{\n      acc <- v0\n    }}\n  }}\n}}\n",
            mimz_core::REPEAT_BUDGET + 1
        );
        let mut s = sim(&src);
        s.set("rst", Bits::Small(0)).unwrap();
        s.set("v0", Bits::Small(1)).unwrap();
        let err = s
            .tick("clk")
            .expect_err("over-budget loop must error, not hang or overflow");
        assert!(err.msg.contains("`loop` would unroll"), "got: {}", err.msg);
    }

    #[test]
    fn set_and_peek_round_trip_a_wide_value() {
        let src =
            "module M(WIDTH: int = 200) {\n  in a: bits[WIDTH]\n  out b: bits[WIDTH]\n  b = a\n}\n";
        let f =
            mimz_core::parser::parse(mimz_core::lexer::lex(src).expect("lexes")).expect("parses");
        let design =
            super::super::elaborate::elaborate(&f, None, &std::collections::BTreeMap::new())
                .expect("elaborates");
        let mut sim = Sim::new(design);
        let wide_val =
            super::super::value::Bits::Wide(super::super::wide::from_u128(0xDEADBEEF, 200));
        sim.set("a", wide_val.clone()).expect("a is drivable");
        assert_eq!(sim.peek("a").expect("a is readable"), wide_val);
    }

    #[test]
    fn combinational_cycle_is_reported() {
        // `a = b; b = a` is a pure combinational loop. Elaboration does not
        // reject it (that is the checker's job); the kernel's resolver must catch
        // it at settle time rather than spin.
        let s = sim(
            "module Cyc {\n  out y: bits[8]\n  wire a: bits[8] = b\n  wire b: bits[8] = a\n  y = a\n}\n",
        );
        let err = s.peek("y").unwrap_err();
        assert!(
            err.msg.contains("cycle"),
            "expected a cycle error, got: {}",
            err.msg
        );
    }

    #[test]
    fn bitwise_not_of_a_wide_register_reset_to_zero_flips_every_bit() {
        // Regression: a `bits[200]` register reset to 0 initialized via a
        // width-unaware `Val::new(0, 200, ..)` stayed `Bits::Small` (0 fits
        // trivially in a u128) even though its declared width is 200. `~r`
        // then dispatched on `is_wide()` alone, silently flipping only the
        // low 128 bits instead of all 200 — wrong output, no error.
        let mut s = sim(
            "module M(WIDTH: int = 200) {\n  clock clk\n  reset rst\n  out y: bits[WIDTH]\n  \
             reg r: bits[WIDTH] = 0\n  on rise(clk) { r <- ~r }\n  y = r\n}\n",
        );
        s.set("rst", Bits::Small(0)).unwrap();
        s.tick("clk").unwrap();
        let Bits::Wide(limbs) = s.peek("y").unwrap() else {
            panic!("a 200-bit signal must snapshot as Bits::Wide");
        };
        assert_eq!(
            crate::sim::wide::to_decimal_string(&limbs, 200, false),
            // 2^200 - 1: every one of the 200 bits set.
            "1606938044258990275541962092341162602522202993782792835301375"
        );
    }

    #[test]
    fn bit_indexed_write_above_bit_127_on_a_wide_register_does_not_panic() {
        // Regression: `reg[i] <- v` reconstructed the result via raw
        // `1u128 << i`, which panics ("attempt to shift left with
        // overflow") for any index >= 128 on a register wider than 128
        // bits — a legal, reachable index for such a register.
        let mut s = sim(
            "module M {\n  clock clk\n  reset rst\n  in v: bit\n  out y: bits[200]\n  \
             reg shift: bits[200] = 0\n  on rise(clk) { shift[150] <- v }\n  y = shift\n}\n",
        );
        s.set("rst", Bits::Small(0)).unwrap();
        s.set("v", Bits::Small(1)).unwrap();
        s.tick("clk").unwrap();
        let Bits::Wide(limbs) = s.peek("y").unwrap() else {
            panic!("a 200-bit signal must snapshot as Bits::Wide");
        };
        assert!(super::wide::bit_at(&limbs, 150), "bit 150 must be set");
        assert!(
            !super::wide::bit_at(&limbs, 149),
            "neighboring bits untouched"
        );
        assert!(
            !super::wide::bit_at(&limbs, 151),
            "neighboring bits untouched"
        );
        assert_eq!(
            super::wide::count_ones(&limbs),
            1,
            "exactly one bit set across all 200 bits"
        );
    }

    #[test]
    fn slice_indexed_write_above_bit_127_on_a_wide_register_does_not_panic() {
        // Same class of regression as the bit-indexed case, for the
        // `reg[hi:lo] <- v` slice-write path (`value::mask(w) << lo`
        // overflowing for `lo >= 128`).
        let mut s = sim(
            "module M {\n  clock clk\n  reset rst\n  in v: bits[8]\n  out y: bits[200]\n  \
             reg r: bits[200] = 0\n  on rise(clk) { r[159:152] <- v }\n  y = r\n}\n",
        );
        s.set("rst", Bits::Small(0)).unwrap();
        s.set("v", Bits::Small(0xAB)).unwrap();
        s.tick("clk").unwrap();
        let Bits::Wide(limbs) = s.peek("y").unwrap() else {
            panic!("a 200-bit signal must snapshot as Bits::Wide");
        };
        for i in 0..8u32 {
            assert_eq!(
                super::wide::bit_at(&limbs, 152 + i),
                (0xABu32 >> i) & 1 == 1,
                "bit {} of the written byte",
                152 + i
            );
        }
        assert_eq!(
            super::wide::count_ones(&limbs),
            0xABu32.count_ones(),
            "bits outside [159:152] stay zero"
        );
    }

    #[test]
    fn regs_init_to_a_wide_reset_value_and_wide_comparisons_still_work() {
        // A register wider than 128 bits, reset to a small nonzero value,
        // must be readable/comparable without panicking through the
        // width-aware construction path.
        let s = sim(
            "module M {\n  clock clk\n  reset rst\n  out y: bits[200]\n  \
             reg r: bits[200] = 5\n  on rise(clk) { r <- r +% 1 }\n  y = r\n}\n",
        );
        let Bits::Wide(limbs) = s.peek("y").unwrap() else {
            panic!("a 200-bit signal must snapshot as Bits::Wide even before any tick");
        };
        assert_eq!(crate::sim::wide::to_decimal_string(&limbs, 200, false), "5");
    }

    #[test]
    fn a_wide_register_resets_to_a_nonzero_literal_past_128_bits() {
        // 1361129467683753853853498429727072845824 == 2^130 — bit 130 set,
        // everything else 0. Reset values past the old 128-bit ceiling
        // (BUG-13 layer 2) must fold and elaborate correctly, not just
        // small ones (the prior test's `5`).
        let s = sim("module M {\n  clock clk\n  reg r: bits[200] = \
             1361129467683753853853498429727072845824\n  out y: bit\n  y = r[0]\n}\n");
        let bits = s.peek("r").unwrap();
        assert_eq!(
            value::bits_to_decimal_string(&bits, 200, false),
            "1361129467683753853853498429727072845824"
        );
    }

    // --- `sync loop` elaboration timing (Task 10) ---
    //
    // Moved here (from `mimz-core`'s `elaborate::tests`) when `elaborate`
    // was promoted to `mimz-core`: these tests tick a live `Sim`, which is
    // a `mimz-sim`-only type, so they belong with the kernel rather than
    // the elaborator.

    /// `start` pulsed for one cycle → `done` pulses exactly `hi - lo + 1`
    /// cycles later (counting the cycle `start` was sampled as cycle 1); a
    /// held-high `start` does not re-trigger the run mid-flight, because the
    /// lowered FSM only samples `start` from its idle branch (see
    /// `ast::sync_loop_lower::lower_sync_loop`'s `running_r` gate) — while
    /// `running_r` is set, the running branch never re-reads `start` at all.
    /// This exercises the lowered `Reg`/`On` items flowing through the real
    /// `kernel::Sim`, i.e. `kernel.rs`'s existing `tick_edge` dispatch with
    /// zero changes to that file.
    #[test]
    fn sync_loop_timing_and_no_mid_run_retrigger() {
        let mut s = sim(
            "module M {\n  clock clk\n  reset rst\n  sync loop s on rise(clk) (i: 0..4) -> result: bits[4] = 0 {\n    result <- result + 1\n  }\n}\n",
        );
        s.set("rst", Bits::Small(1)).unwrap();
        s.tick("clk").unwrap();
        s.set("rst", Bits::Small(0)).unwrap();
        s.set("s_start", Bits::Small(1)).unwrap();
        s.tick("clk").unwrap(); // idle -> running, cnt = lo = 0
        s.set("s_start", Bits::Small(1)).unwrap(); // held high through the run — must not re-trigger
        for _ in 0..3 {
            assert_eq!(
                s.peek("s_done").unwrap(),
                Bits::Small(0),
                "must not pulse done before hi - lo cycles elapse"
            );
            s.tick("clk").unwrap();
        }
        assert_eq!(
            s.peek("s_done").unwrap(),
            Bits::Small(0),
            "still one cycle short of hi - lo + 1"
        );
        s.tick("clk").unwrap();
        assert_eq!(
            s.peek("s_done").unwrap(),
            Bits::Small(1),
            "done must pulse exactly hi - lo + 1 cycles after start was sampled"
        );
        assert_eq!(s.peek("s_result").unwrap(), Bits::Small(4));
    }

    /// Final whole-branch review, Finding 1: a `SyncLoop` nested inside a
    /// `const if` winning branch is checker-accepted (`checker::names`
    /// recurses into `ConstIf` branches when declaring names) and
    /// emitter-supported (`emit_verilog::module::flatten_items` recurses the
    /// same way) — the simulator must lower it too, instead of pushing the
    /// raw `SyncLoop` node onto the worklist where it hits the `unreachable!()`
    /// arm. Regression for the pre-fix panic (`elaborate_module`'s
    /// `lowered_sync_loops` only scanned direct `m.items` children).
    #[test]
    fn sync_loop_nested_in_const_if_elaborates_and_ticks() {
        let mut s = sim("module M {\n  clock clk\n  reset rst\n  \
             const if (1) {\n    \
             sync loop s on rise(clk) (i: 0..4) -> result: bits[4] = 0 {\n      result <- result + 1\n    }\n  \
             }\n}\n");
        s.set("rst", Bits::Small(1)).unwrap();
        s.tick("clk").unwrap();
        s.set("rst", Bits::Small(0)).unwrap();
        s.set("s_start", Bits::Small(1)).unwrap();
        s.tick("clk").unwrap();
        for _ in 0..4 {
            s.tick("clk").unwrap();
        }
        assert_eq!(s.peek("s_done").unwrap(), Bits::Small(1));
        assert_eq!(s.peek("s_result").unwrap(), Bits::Small(4));
    }

    // ---- BUG-15: bundle-field expansion at instance ports / fn call args ----
    //
    // Same reasoning as the `sync loop` timing tests above: both regression
    // tests here drive a live `kernel::Sim`, so they moved with `elaborate`'s
    // promotion to `mimz-core` rather than staying in `elaborate::tests`.

    #[test]
    fn bundle_typed_instance_input_port_connection_flattens_per_field() {
        // A bundle-typed wire connected to a bundle-typed instance input port
        // used to fail entirely: the child's flattened field names
        // (`req_valid`/`req_data`) never matched the user-written connection's
        // port name (`req`), so the "input is not connected" error always fired.
        let f = mimz_core::parser::parse(
            mimz_core::lexer::lex(
                "bundle Handshake(W: int = 8) {\n  valid: bit\n  data: bits[W]\n}\n\
                 module Child {\n  in req: Handshake(W: 8)\n  out y: bits[8]\n  \
                 y = if req.valid { req.data } else { 0 }\n}\n\
                 module Parent {\n  in v: bit\n  in d: bits[8]\n  out y: bits[8]\n  \
                 wire req: Handshake(W: 8) = { valid: v, data: d }\n  \
                 let c = Child() { req: req }\n  y = c.y\n}\n",
            )
            .expect("lexes"),
        )
        .expect("parses");
        let mut s = Sim::new(
            elaborate(&f, Some("Parent"), &BTreeMap::new())
                .expect("bundle-typed instance connection elaborates"),
        );
        s.set("v", Bits::Small(1)).unwrap();
        s.set("d", Bits::Small(42)).unwrap();
        assert_eq!(s.peek("y").unwrap(), Bits::Small(42));
        s.set("v", Bits::Small(0)).unwrap();
        assert_eq!(s.peek("y").unwrap(), Bits::Small(0));
    }

    #[test]
    fn bundle_typed_fn_call_argument_expands_to_one_arg_per_field() {
        // A bundle-typed value passed whole as a `fn` call argument used to
        // reach the evaluator as a single unresolvable identifier — the
        // callee's declared param has no bundle case in `eval_fn_call`'s
        // binding loop, and the caller's own bundle-typed signal was never
        // split into its constituent fields at the call site.
        let f = mimz_core::parser::parse(
            mimz_core::lexer::lex(
                "bundle Handshake(W: int = 8) {\n  valid: bit\n  data: bits[W]\n}\n\
                 fn pick(req: Handshake(W: 8)) -> bits[8] {\n  \
                 if req.valid { return req.data }\n  0\n}\n\
                 module M {\n  in v: bit\n  in d: bits[8]\n  out y: bits[8]\n  \
                 wire req: Handshake(W: 8) = { valid: v, data: d }\n  \
                 y = pick(req)\n}\n",
            )
            .expect("lexes"),
        )
        .expect("parses");
        let mut s = Sim::new(
            elaborate(&f, None, &BTreeMap::new())
                .expect("bundle-typed fn call argument elaborates"),
        );
        s.set("v", Bits::Small(1)).unwrap();
        s.set("d", Bits::Small(7)).unwrap();
        assert_eq!(s.peek("y").unwrap(), Bits::Small(7));
        s.set("v", Bits::Small(0)).unwrap();
        assert_eq!(s.peek("y").unwrap(), Bits::Small(0));
    }
}
