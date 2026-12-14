# Phase 2: `pipeline(stages = N)`

> Status: 🟡 design (2026-12-14). Part of
> [`phase-2-ir-synthesis.md`](phase-2-ir-synthesis.md) (language-features
> track). Origin: `docs/Ideas/language_plan.md` section 6.1, narrowed to the
> honest version (never promises Fmax).

## What it is

A long chain of logic between two registers limits how fast the clock can run:
the clock period must cover the slowest chain. **Pipelining** cuts the chain
with extra registers, so each piece is shorter and the clock can go faster. The
price is **latency**: the result appears N clock cycles after the inputs, not in
the same cycle. Throughput stays one result per cycle.

Today you write each stage register by hand (`reg s1`, `reg s2`, an `on` block
that shifts them). `pipeline` writes that for you and, above all, makes the
latency visible in the source: `stages = 3` reads as "this value is 3 cycles
late".

## Proposed syntax

```mimz
module Mac {
  clock clk
  reset rst
  in a: bits[8]
  in b: bits[8]
  out y: bits[16]

  wire product = pipeline(a * b, stages = 3, clock = clk)
  y = product
}
```

- `pipeline(expr, stages = N, clock = c)` is an expression with the type of
  `expr`. It is the value of `expr` delayed by `N` rising edges of `c`.
- `N` is a compile-time constant, 1 or more (E-code for 0 or non-constant).
- `clock = c` is required (a module may have several clocks; no guessing). `c`
  must be a clock of the module.
- The stage registers reset to 0 under the module's reset, like any `reg`
  (spec/02: no uninitialized state). So the output is 0 for the first N cycles
  after reset.
- Allowed as the initializer of a `wire` (like `sync.pulse`), not nested inside
  other expressions, `repeat`, `const if` or `foreach` in v1.
- The result is read in the clock domain of `c`; the clock-domain checker treats
  it as a register output of `c`, so it cannot silently cross domains.

## Lowering

Pure sugar, the same pattern as `sync.pulse` (`ast/sync_prim_lower.rs`): N hidden
registers `__pipe_<wire>_0 .. _N-1` and one `on rise(c)` block that loads stage 0
from `expr` and shifts the rest; the wire becomes the last stage. Names derive
from the wire's own name, so they are unique (E0003) and deterministic. The
emitter, simulator and IR then see ordinary registers: no new IR cell, no new
backend work.

All N registers sit after the logic. That is the shape a synthesis tool's
retimer wants (it can move them backwards into `expr`), but `mimz` itself does
no retiming and never promises a clock speed. A `mimz build --retime` flag that
passes Yosys `synth_ice40 -retime` is a follow-up, not part of this change.

## Keyword

`pipeline` is already a reserved word (lang/keywords.toml; spec/03 "v0.3
backlog"). Promoting it to a keyword goes through the R11 chain: the keyword
table with its Tanglish and Tamil spellings, spec/03, the TextMate grammar and a
lexer test. The spellings need the maintainer's choice (see open questions).

## Non-goals

- Automatic retiming or balancing (needs timing models only the synthesis tool
  has).
- Pipelining a module boundary or a whole `fn`; a stage in the middle of an
  expression (`pipeline` marks the end only; write two for two cuts).
- Valid/ready bookkeeping (that is the channels feature).
- Stalls: every stage advances every cycle.

## Verification

1. Parser tests: the call shape, `stages`/`clock` arguments, E-codes.
2. Checker tests: constant `stages`, known clock, placement, domain of the
   result, width of the wire.
3. Emit test: the lowered Verilog equals the hand-written shift register.
4. Simulation test: the value arrives exactly N cycles late, and reads 0 until
   then; a reset in flight clears the stages.
5. IR test: lowered through `ir::lower`, `ir::exec` agrees with the simulator.
6. An example in all four flavors (R9) with byte-identical Verilog.

## Tasks

- [ ] Spec/02 section and a Decision entry (this doc is the draft)
- [ ] Keyword promotion (R11): table, spec/03, grammar, lexer test
- [ ] Parser, AST node, checker rules (new E-codes), `explain` entries
- [ ] Lowering pass and the emit/sim/IR call sites
- [ ] Tests 1 to 5, example (6), docs, log

## Open questions

1. **Tamil and Tanglish spellings of `pipeline`** (keyword table).
2. **Syntax:** call form above, or the block form from the idea doc
   (`pipeline(stages = 3) { ... }` with the registers placed by the compiler).
   The call form is proposed: it is one expression, needs no new block grammar,
   and says exactly what is delayed.
3. **Reset value:** 0 (proposed, matches `reg`) or "no reset, data-path only".
