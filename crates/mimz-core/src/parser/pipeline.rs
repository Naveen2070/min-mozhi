//! `wire p = pipeline(expr, stages = N, clock = c)`: `expr` delayed by `N`
//! rising edges of `c` (spec/02 section 1.3).
//!
//! Pure sugar, expanded right here into the registers you would write by hand,
//! so the checker, emitter, simulator and IR see ordinary hardware and need no
//! new node. Same idea as `sync.pulse` (`ast::sync_prim_lower`), but done at
//! parse time because `stages` is a literal: the number of registers is known
//! before any elaboration.
//!
//! ```text
//! wire p = pipeline(a * b, stages = 3, clock = clk)
//! ```
//!
//! becomes
//!
//! ```text
//! reg __pipe_p_0: T = 0   reg __pipe_p_1: T = 0   reg __pipe_p_2: T = 0
//! on rise(clk) { __pipe_p_0 <- a * b   __pipe_p_1 <- __pipe_p_0   __pipe_p_2 <- __pipe_p_1 }
//! wire p: T = __pipe_p_2
//! ```
//!
//! where `T` is the wire's written type, or else the type of `expr` (wire type
//! inference, `infer.rs`). The registers reset to 0 under the module's reset,
//! like any `reg`. All of them sit after the logic, the shape a synthesis
//! tool's retimer wants; `mimz` itself does no retiming.
//!
//! Limits (v1): `stages` is a plain number; the stage registers are named from
//! the wire, so the wire must not be declared in a `repeat` that reuses its
//! name.

use super::*;
use crate::bits::Bits;

/// Most stages one `pipeline` may have. Each is a register, so an unbounded
/// number would let a one-line input make a huge netlist.
pub(super) const MAX_STAGES: u128 = 256;

/// A parsed `pipeline(...)` call.
pub(super) struct PipelineCall {
    /// The value being delayed.
    pub inner: Expr,
    /// How many rising edges it is delayed (1 or more).
    pub stages: usize,
    /// The clock whose edges count.
    pub clock: Ident,
}

impl Parser {
    /// `pipeline "(" expr "," named { "," named } ")"` with `stages = N` and
    /// `clock = c` (either order). The `pipeline` keyword is the next token.
    pub(super) fn pipeline_call(&mut self) -> Option<PipelineCall> {
        let start = self.bump().span; // `pipeline`
        self.expect(
            TokKind::LParen,
            "`(` — `pipeline(expr, stages = N, clock = c)`",
        )?;
        let inner = self.expr()?;
        let mut stages: Option<(usize, Span)> = None;
        let mut clock: Option<Ident> = None;
        while self.eat(&TokKind::Comma) {
            self.skip_newlines();
            let key = self.peek().clone();
            match &key.kind {
                TokKind::Ident(n) if n == "stages" => {
                    self.bump();
                    self.expect(TokKind::Assign, "`=` after `stages`")?;
                    let value = self.peek().clone();
                    let TokKind::Int { value: v, .. } = &value.kind else {
                        self.error(
                            value.span,
                            "E1118",
                            "`stages` must be a plain number",
                            "write the stage count as a number: `stages = 3` (a name or an expression is not supported yet)",
                        );
                        return None;
                    };
                    self.bump();
                    let n = match v {
                        Bits::Small(n) => *n,
                        _ => u128::MAX,
                    };
                    if !(1..=MAX_STAGES).contains(&n) {
                        self.error(
                            value.span,
                            "E1118",
                            format!("`stages` must be between 1 and {MAX_STAGES}"),
                            "each stage is a register; for no delay, leave `pipeline` out",
                        );
                        return None;
                    }
                    if stages.replace((n as usize, key.span)).is_some() {
                        self.error(
                            key.span,
                            "E1118",
                            "`stages` is given twice",
                            "give `stages = N` once",
                        );
                        return None;
                    }
                }
                TokKind::Kw(Kw::Clock) => {
                    self.bump();
                    self.expect(TokKind::Assign, "`=` after `clock`")?;
                    let name = self.ident("a clock name (`clock = clk`)")?;
                    if clock.replace(name).is_some() {
                        self.error(
                            key.span,
                            "E1118",
                            "`clock` is given twice",
                            "give `clock = c` once",
                        );
                        return None;
                    }
                }
                _ => {
                    self.error(
                        key.span,
                        "E1118",
                        format!("unexpected {} in `pipeline(...)`", kind_name(&key.kind)),
                        "after the value come `stages = N` and `clock = c`",
                    );
                    return None;
                }
            }
        }
        self.skip_newlines();
        self.expect(
            TokKind::RParen,
            "`)` — `pipeline(expr, stages = N, clock = c)`",
        )?;
        let (Some((stages, _)), Some(clock)) = (stages, clock) else {
            self.error(
                start,
                "E1118",
                "`pipeline` needs both `stages = N` and `clock = c`",
                "a pipeline counts the edges of one clock, so name it: \
                 `pipeline(expr, stages = 3, clock = clk)`",
            );
            return None;
        };
        Some(PipelineCall {
            inner,
            stages,
            clock,
        })
    }

    /// The registers and the clocked block for `wire name: ty = pipeline(..)`,
    /// and the expression the wire is then driven by (the last stage).
    pub(super) fn pipeline_items(&mut self, name: &Ident, ty: &Type, call: PipelineCall) -> Expr {
        let sp = name.span;
        let stage = |i: usize| format!("__pipe_{}_{i}", name.name);
        let ident = |n: &str| Ident {
            name: n.to_string(),
            span: sp,
        };
        let name_expr = |n: &str| Expr {
            kind: ExprKind::Ident(n.to_string()),
            span: sp,
        };
        let mut body = Vec::new();
        for i in 0..call.stages {
            self.extra.push(ModuleItem::Reg {
                name: ident(&stage(i)),
                ty: ty.clone(),
                reset: Expr {
                    kind: ExprKind::Int {
                        value: 0u128.into(),
                        raw: "0".into(),
                    },
                    span: sp,
                },
            });
            let rhs = if i == 0 {
                call.inner.clone()
            } else {
                name_expr(&stage(i - 1))
            };
            body.push(SeqStmt::Assign {
                lhs: LValue {
                    base: ident(&stage(i)),
                    index: None,
                    span: sp,
                },
                rhs,
            });
        }
        self.extra.push(ModuleItem::On(OnBlock {
            clock: call.clock.clone(),
            edge: Edge::Rise,
            body,
            span: sp,
        }));
        name_expr(&stage(call.stages - 1))
    }
}
