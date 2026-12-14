# Phase 2 - IR + Synthesis

> **Own your middle layer.**
> Window: months 11–22 · Status: 🟡 in progress - language-features track
> underway (see checked items below); IR design/lowering/format/validation
> shipped 2026-09-04 (see "IR" section); optimizer + synthesis path (Yosys
> flow, bitstream) not started

## Goal

A Min-Mozhi intermediate representation (netlist-level) and a path to real
FPGA hardware via the open toolchain: `.mimz → IR → Yosys/nextpnr → bitstream`.
Verilog-2005 + Yosys/nextpnr is **this phase's standing backend strategy** -
the pragmatic path to real hardware now, since own logic synthesis is
research-grade (Yosys/nextpnr represent a decade-plus of community
engineering). This is a sequencing choice, not a verdict against ever
building a native backend: that ambition genuinely lives in Phase 3
(see [`ROADMAP.md`](../../ROADMAP.md)), pursued if/when the maintainer wants
to build it - see Risks below. Everything in this phase's IR/optimizer work exists to feed
the Yosys toolchain in the meantime.

## Work items

### Verilog FFI (high priority - sequence before further language-feature work)

The single highest-leverage gap for adoption beyond education: without a way
to instantiate existing Verilog/SystemVerilog IP (vendor primitives, AXI
interconnects, DDR controllers, existing SV modules) from Min-Mozhi, the
language hits a hard ceiling the moment a real design needs anything it
doesn't already have a construct for. Promoted out of the Synthesis-path
list below to its own item - this should land before further Tier-3
language-feature work, now that Enum Variant Construction has shipped
(below).

- [x] Design the **external Verilog wrapping** construct (Constitution: emit + wrap Verilog) - spec bump + Decision log required before any code,
      same gate as every other new construct in this plan -
      **✅ DONE 2026-07-15 (spec/02 section 1.5c)** - `extern module Name(params) { doc: "...", ports }`,
      `ModuleTarget` shared real/extern resolution, `warn`/`strict` sim taint,
      `mimz.toml`/`--extern-src` file wiring - `tests/fixtures/extern/pll.mimz`
      (excluded from the `examples/` five-flavor sweep - needs a companion `.v` file)

### IR

- [x] Design Min-Mozhi IR: typed netlist (cells, nets, widths, clock domains preserved) -
      **✅ DONE 2026-09-04** (`crates/mimz-core/src/ir/mod.rs`) - bit-addressable
      `NetId`/`Bits` (LSB-first), 30 `CellKind` variants (arithmetic/logic/compare/
      mux/concat/slice/`Dff`/`Mem`/`BlackBox`/`Const`), `Module::signals` for
      named-net lookup. Contract written up as `spec/07-ir.md` (2026-10-02),
      which also recorded a synthesis blocker found while writing it
      (`elaborate` dropped `async reset`'s marker, so every reset was
      synchronous); **resolved 2026-10-02** by the `Adff` cell kind (spec/07
      v0.2, section 3.5; `docs/audit/gaps.md` GAP-1 sub-gap). The remaining
      reset limits are in spec/07 section 3.6
- [x] AST → IR lowering (enums encoded, match → mux trees, regs → FF cells) -
      **✅ DONE 2026-09-04, extended through 2026-09-08** (`ir/lower.rs`) -
      consumes the promoted `elaborate::Design`; registers → `Dff`, memories →
      `Mem` with **N independent read ports** (`read_ports: Vec<(Bits, Bits)>`)
      sharing one write port, `fn` calls inlined via continuation-splicing
      (including array-typed params, flattened to N per-element scalars, and
      constant/runtime plain-vector bit-select `v[i]`), `extern module`
      instances → `BlackBox` cells. Nothing
      in the example corpus is left unlowerable. The gaps this item once
      listed (`min`/`max`/`abs`/`extend` and signed values, `foreach`/loop
      unrolling in `fn` bodies, the `fn` `if`/`return` literal sizing,
      bit-select writes `q[3] <- ...`, `??` on a bundle-typed `fn` parameter)
      were all closed in 2026-09 (signed `Bits` 2026-09-20, loops 2026-09-22;
      see `docs/audit/gaps.md` GAP-1 sub-gaps). Checked against the code
      2026-12-12: `ir::Bits` carries `signed`, and the 293 `ir` unit tests
      pass. Still open and tracked in gaps.md: the optimizer's known limits,
      the `mimz ir` failure-report limits, and a few IR Verilog backend limits.
- [x] IR text format (dumpable, diffable, hand-writable for tests) -
      **✅ DONE 2026-09-04** (`ir/print_line.rs` + `ir/parse_line.rs`, line-based;
      `ir/print_sexpr.rs`, s-expr dump-only) - golden snapshots in
      `tests/golden/ir/`; `Module::extern_decls`/`signals` don't round-trip
      through text (documented v1 boundary)
- [x] IR validation pass (re-checks single-driver, widths - defense in depth) -
      **✅ DONE 2026-09-04, extended 2026-09-08** (`ir/validate.rs`) - 6 checks
      (driver/undriven nets, fixed-width pin contracts e.g. `Mux.sel`,
      same-width a/b pairs on bitwise/comparison/logical cells, combinational
      cycles, black-box port shape against declared extern ports, output port
      width against its source declaration - matching `ir/validate.rs`'s own
      module doc comment); rejection-fixture corpus in
      `tests/fixtures/ir_errors/` + `tests/ir_validation.rs`.

  IR executor (`ir/exec.rs`) and an IR-vs-kernel differential fuzz leg
  (`tests/differential_fuzz.rs`) also shipped alongside the above, covering
  exit criterion #2's simulation-equivalence requirement for everything the
  lowering pass actually reaches. See `docs/architecture.md` section 2 (IR row)
  and the retired `phase-2-ir-design.local.md`/`phase-2-ir-plan.local.md` (19
  tasks, folded in here) for full design rationale and task-by-task history.

  Coverage snapshot (throwaway probe, lex → parse → check →
  `elaborate_project` → `ir::lower` → `ir::validate` over every
  `examples/**/*.mimz` file standalone), as of 2026-09-23's Mux-width-gaps
  plan: **212/224**, up from a 129/224 baseline. Every previously-tracked
  `ir::lower`/`ir::validate` gap this plan and its predecessors named is
  closed, including the 24-file `Mux` `WidthMismatch` class found by the
  2026-09-10 plan's own Task 8 re-run and closed by
  `docs/superpowers/plans/2026-09-23-ir-mux-width-gaps.local.md` (see
  `docs/audit/gaps.md` GAP-1). The remaining 12 non-passing files are the
  documented cross-file `import`/`include` standalone-probe artifact, not a
  real gap — those files never fail through the real multi-file `mimz
build`/`mimz test` path. Exit criterion #2's "lower to IR, pass IR
  validation" clause is now met for the full example corpus. The "survive
  optimizer passes" clause is met for every example that lowers
  `validate`-clean as of 2026-09-27 (`tests/ir_opt_corpus.rs`, see the
  Optimizer section below). Resolving imports through `load_project` (which
  that test does and this standalone probe did not) surfaced one more real
  gap, `ripple_adder.mimz` panicking in `ir::lower`, fixed 2026-09-29
  (`docs/audit/gaps.md` GAP-1).

### Optimizer (first passes)

- [x] Constant folding / propagation
- [x] Dead signal & dead cell elimination
- [x] Mux-tree simplification

> `ir::opt::fold_constants` (2026-09-24,
> `docs/superpowers/specs/2026-09-24-ir-const-fold-design.local.md`) is a
> standalone pass, wired 2026-10-01 into `ir::opt::optimize` together with the
> other two and reached through `mimz ir`. It also leaves the cells it
> folded around as dead upstream cells, which is dead-cell elimination's job.
>
> `ir::opt::eliminate_dead_cells` (2026-09-27,
> `docs/superpowers/specs/2026-09-27-ir-dead-cell-elim-design.local.md`) is
> likewise a standalone pass, wired 2026-10-01 into `ir::opt::optimize`. It
> removes only combinational cells. Dead registers, memories and black boxes
> are always kept, and eliminating those is still open (a future
> full-liveness pass). After a removal it also drops the removed cells' nets
> from `Module::nets`, renumbering the rest, and drops any `Module::signals`
> entry that pointed at them.
>
> `ir::opt::simplify_muxes` (2026-09-27,
> `docs/superpowers/specs/2026-09-27-ir-mux-simplify-design.local.md`) is
> likewise a standalone pass, wired 2026-10-01 into `ir::opt::optimize`. It
> bypasses a mux with a
> constant select, a mux bit whose two data bits agree, and an inner mux on
> the same select, by rewiring readers; `eliminate_dead_cells` then removes
> the bypassed muxes. `tests/ir_opt_corpus.rs` runs all three passes to a
> fixpoint over every module of every example and extern fixture (each lowered
> as its own top; 230 modules, none skipped, as of 2026-10-02) and checks the
> result stays
> `validate`-clean with identical outputs over 4 ticks; the passes cut the
> corpus's muxes from 1064 to 709 (measured 2026-09-27 over 216 examples).
> That meets exit criterion #2's "survive optimizer passes" clause for those
> designs. The four `alu.mimz` flavors (two modules, no top named) were
> skipped until 2026-10-02; the test now pins its exact skip list
> (`EXPECTED_SKIPS`, empty). Since 2026-09-29 `ripple_adder.mimz` lowers and
> extern designs (`tests/fixtures/extern/`) are `validate`-clean and in the
> corpus too.
>
> Wiring (2026-10-01,
> `docs/superpowers/specs/2026-10-01-ir-pipeline-cli-design.local.md`):
> `ir::opt::optimize` runs all three passes to a fixpoint (cap 32 rounds), and
> `mimz ir` is its first CLI caller (lower, validate, optimize, validate,
> print; a lowering failure is reported as an IR limitation or an internal
> compiler error).
>
> Left for later (non-goals of that spec): `mimz build` and the synthesis
> path; per-pass switches (`--passes fold,mux,dce`); parsing or
> round-tripping the printed IR; correct source spans in multi-file projects
> (gaps.md). `Display` for `ir::validate::ValidationError` was added
> 2026-10-02 (synthesis pre-prep Task 3).

### Synthesis path (pragmatic first)

> Toolchain: OSS CAD Suite (`docs/BUILD.md` section 1). On Windows builds
> the default `synth_ice40` crashes in ABC9 (upstream text-mode bug), so the
> Windows flow uses `synth_ice40 -noabc`; Linux (CI) runs the default flow
> and has no such bug (2026-10-02).

Synthesis v1 is two phases, both from the same IR (Decision 2026-10-02,
`docs/log/2026-10-02.md`). Before either: the pre-prep plan
(`docs/superpowers/plans/2026-10-02-synthesis-pre-prep.local.md`).

- [x] **v1 phase 1:** IR → structural Verilog-2005 emitter (one operation
      per line, explicit widths and signs), read by Yosys with
      `read_verilog`; output also simulated in Icarus as an independent
      check of the IR → Verilog step - ✅ 2026-10-04:
      `mimz build --board icebreaker` (`mimz_core::backend::verilog`,
      `mimz::build`, E1501-E1506); every corpus module's emitted Verilog matches
      `ir::exec` in Icarus (224/230, 6 pinned skips); 7 designs synthesized
      by Yosys match `ir::exec` in Icarus with the iCE40 cell models; CI
      `synth` job (Linux, pinned OSS CAD Suite 2026-10-01). Deferred review
      items: phase 1 plan Task 9
- [x] **v1 phase 2:** ✅ 2026-12-12 (default netlist of `mimz build`; `--netlist verilog` keeps the other): IR → Yosys JSON netlist (`read_json`), a second
      backend from the same IR (not a conversion of the Verilog); exact
      bit-for-net mapping, no Verilog width/sign rules in between -
      design 2026-12-12: [`phase-2-yosys-json-backend.md`](phase-2-yosys-json-backend.md)
- Block RAM needs **no new IR form** (checked 2026-12-12, Yosys 0.33). A
  memory whose read feeds a register (`reg r <- m[raddr]`) already maps to one
  iCE40 `SB_RAM40_4K`: Yosys folds the output register into a synchronous read
  port. Only a combinational read (`rdata = m[raddr]`) is built from
  flip-flops (a 256 x 8 RAM: 2048 flip-flops + 1880 LUTs, against 1 block RAM
  - about 27 flip-flops + 15 LUTs). The flip-flops left beside the block RAM
    are Yosys's own write-port handling: hand-written Verilog gives the same
    count. Pinned by `tests/synth_flow.rs`
    (`a_registered_read_maps_to_block_ram_and_a_combinational_read_does_not`,
    and `RamReg` in the Icarus equivalence set).
- Design: `docs/superpowers/specs/2026-10-02-synthesis-v1-design.local.md`
  (`mimz build --board icebreaker`, PCF + board presets, toolchain from
  PATH or a suite root, verified by IR-Verilog and post-synthesis
  simulation against `ir::exec`).
- **Non-goals for v1:** timing constraints beyond `--freq`; FPGA families other than
  iCE40; flashing a board (`iceprog`, for when a board arrives); moving
  `mimz compile` onto the IR; source locations in multi-file projects;
  fixing BUG-77/78/79. **Known difference (BUG-79):** in hierarchical
  designs with more than one reset, `mimz sim` clears every register on
  any reset, while the IR and the synthesized hardware reset each register
  by its own module's reset.
- [x] Yosys + nextpnr flow scripted: `mimz build blink.mimz --target ice40` -
      ✅ 2026-10-04 as `mimz build blink.mimz --board icebreaker` (a board
      preset instead of a bare `--target`; `--pcf` for any iCE40 board)
- [x] Bitstream produced and verified **in CI/emulation** (no board owned yet - decision D8) -
      ✅ 2026-10-04: CI `synth` job builds a bitstream and checks Yosys's
      netlist against `ir::exec` (post-synthesis simulation); not yet run
      on real hardware
- [ ] Hello-hardware demo on a real iCE40 board (iCEBreaker) - **when a board is acquired**

### Study track (feeds Phase 3)

- [ ] Study Yosys internals: techmapping, ABC interaction
- [ ] Document findings in `docs/log/` as study notes

### Clock-domain crossing (deferred from spec v0.1)

- [x] Design explicit CDC construct (`sync`) - spec update + Decision log entry
      **✅ DONE 2026-07-20 (spec/02 section 1.2b, E0702–E0705)** - `sync.double_flop`
      and `sync.pulse` 1-bit primitives; cross-domain reads without one become
      checker error E0701.

### Language features (window: alongside IR work - from `docs/Ideas/language_plan.md` sections 7 (feasibility triage) and 10 (HDL parity gap analysis), Tier 3)

This is the single source of truth for the triaged feature backlog; the
phase-4 plan only points here. The ground rules:

- Every item needs a spec section + a Decision block BEFORE code.
- Every new keyword (`secret`, `declassify`, `default`, `pipeline`, `interface`,
  `chan`, `prove`, `fixed`, `requires`, `ensures`, …) needs Tanglish + Tamil
  spellings through lang/keywords.toml + native-speaker review (English-only while
  reserved, R11).
- The `..` spread operator is reserved at the lexer/grammar level (not the keyword
  table) when interfaces/bundles are specced.

Order below is the build order from the triage; items late in the list may slip
to the Phase 3 window.

RTL-parity pull-forward (added from the HDL gap analysis,
`docs/Ideas/language_plan.md` section 10, 2026-06-15) - synthesizable gaps vs
VHDL/Verilog/SV, ordered cheapest-first; these precede the original Tier-3 list:

- [x] **Replication `{N{x}}`** (gap section 10, add-now) - compile-time N; parser +
      checker width + emitter `{N{x}}`. Smallest single win, no new keyword.
      **✅ DONE 2026-06-17 (spec/02 v0.2.8)** - `examples/.../replicate.mimz`
- [x] **Don't-care `match` patterns** `0b1??` (gap section 10, add-now) - the
      casex/casez analogue; pattern parsing + exhaustiveness rule.
      **✅ DONE 2026-06-17 (spec/02 v0.2.9)** - `examples/.../priority.mimz`
- [x] **Falling-edge `on fall(clk)`** (gap section 10, add-now) - `fall` promoted
      from reserved to active; negedge sequential block (parser + emitter + checker).
      **✅ DONE 2026-06-17 (spec/02 v0.2.10)** - `examples/.../dual_edge.mimz`
- [x] **Memories / arrays / RAM (`mem`)** (gap section 10) - array type + indexed
      clocked read/write + emitter array; highest "every HDL has it" value.
      **✅ DONE 2026-06-17 (spec/02 v0.2.11, new section 1.11)** -
      `examples/.../regfile.mimz`
- [x] **Combinational `function`** (gap section 10 - NEW, not previously tracked) -
      pure/stateless user functions inlined at emit; unblocks pipe `|>` (8.6)
      **✅ DONE 2026-06-28 (spec/02 v0.2.14)** - `examples/.../fn_*.mimz`
- [x] **Async reset / reset polarity** (gap section 10) - small spec+emitter widening
      over today's sync active-high only. **✅ DONE 2026-06-17 (spec/02 v0.2.12,
      active-high `async reset`)** - `examples/.../async_reset.mimz`; active-low
      polarity still open
- [x] **Packages / namespacing** (gap section 10 - NEW) - modest module-namespacing
      step beyond bare `import`; consider
      **✅ DONE 2026-07-02 (spec/02 v0.2.19, section 1.5b)** - per-file module/enum/bundle
      uniqueness, qualified `a.b.Name` disambiguation (E0110/E0111) -
      `tests/fixtures/packages/qual_top.mimz`
- [x] **Controlled loop `suzhal`/`சுழல்`** (gap section 10) - bounded/FSM-lowered
      iteration distinct from `repeat`; static/provable trip-count bound is the
      load-bearing rule. Both spellings already reserved - **✅ DONE 2026-07-05 (spec v0.2.22)**
- [x] **`foreach`** (gap section 10 - NEW) - sugar over `repeat`/`suzhal` once
      array/`mem` types exist
      **✅ DONE 2026-07-12** - `examples/*/foreach_sum.mimz`, `foreach_fill.mimz`
- [x] **Tagged unions with payloads** (2.7) - FIRST of the original Tier-3 line:
      enums + match exist; payload = tag bits + max-payload bits; gives `Result`
      (4.2) for free
      **✅ DONE 2026-06-28 (spec/02 v0.2.15)** - `examples/.../tagged_packet.mimz`
- [x] **Enum Variant Construction (Payload)** - follow-up to Tagged Unions (2.7):
      `Enum.Variant(expr1, expr2)` construction syntax, positional args, zero new
      error codes (E0806/E0401 reused) - **✅ DONE 2026-07-14 (spec/02 section 5a)** -
      `examples/.../enum_construct.mimz`
- [x] **Interfaces/bundles + destructuring** (2.4) - flatten to nets in the
      emitter; unlocks the next three items - **✅ DONE 2026-07-01 (spec v0.2.18)**
- [x] **Structural interface matching (2.9)** - `A`/`B` bundles with
      identical field shapes now interchange regardless of declared name;
      subset-of-fields + exact-type-on-shared-fields, fully automatic -
      **✅ DONE 2026-07-16** (branch `phase-2-structural-interface-matching`,
      spec/02 section 1.12, new E0910) - also fixed a pre-existing bug where
      bundle-typed ports broke Verilog emission at instantiation
- [ ] **Bundle-typed `fn` return via inlining** (new, discovered 2026-07-16
      alongside 2.9 as BUG-10 in `docs/audit/bugs.md`) - a Verilog
      `function` can only return one value, so a bundle-typed `fn` return
      can't flatten to per-field outputs the way ports/wires/params do
      (fixed 2026-07-16, same day). Needs a different codegen strategy:
      inline the function body at each call site (uniquify locals per call
      site) instead of emitting a real Verilog `function` call. The checker
      already accepts bundle-typed `fn` returns structurally (feature 2.9,
      `check_return_ty`) - this closes the checker/emitter gap that leaves.
      No examples/goldens depend on this today; not urgent, but a real,
      honest gap (spec/02 section 1.12 documents it as open, not silently broken).
- [x] **`?` valid-bundle sugar (2.1 re-targeted)** - `bit?`/`bits[N]?`/
      `signed[N]?` desugar at parse time to `{ valid: bit, data: T }`
      (compiler-synthesized `__Valid`/`__ValidSigned` bundles, reusing
      feature 2.9's structural machinery rather than a new `Type`
      variant); construction is bundle-literal only. New `??` operator
      (lowest precedence, left-assoc, chains): unwrap (`T? ?? T -> T`)
      and OR-mux (`T? ?? T? -> T?`), decided by the right operand's
      shape, no coercion either way (E0911/E0912). Always lowers to an
      ordinary two-way mux - never tri-state - in both the emitter and
      the simulator. **✅ DONE 2026-07-17 (spec/02 v0.2.26, new section 1.12a)** - `crates/mimz-core/src/checker/tests.rs`,
      `crates/mimz-core/src/emit_verilog/mod.rs`; also fixed a
      pre-existing bug where `mimz-sim`'s elaborator never registered
      the `__Valid`/`__ValidSigned` builtins (BUG-14) and documented an
      open pre-existing gap in `mimz-sim`'s instance/fn-arg bundle
      flattening (BUG-15) found while scoping this feature.
- [ ] **Channels tier (a)** (3.1) - Decoupled-style valid/ready/data bundles,
      explicit handshake + must-consume lint on unused channel reads
      (the honest salvage of affine tokens, 1.3)
- [x] Wire type inference (2.3 other half) - `wire sum = a + b` - **DONE
      2026-12-13** (spec v0.2.34). Done in the parser (symbolic type from the
      signals above), not widths.rs; shifts, calls and instance outputs still
      need the annotation (E1117)
- [x] **`default` assignments** (salvaged from 3.2) - value unless assigned this cycle - **DONE 2026-06-30** (branch `phase-2-default-and-const-if`, spec v0.2.17)
- [x] **Item-level const-`if`** (salvaged from 2.6; section 9 confirms 8.4) -
      conditional elaboration as a **keyword**, not a `$` sigil; the general
      `$comptime` interpreter is rejected (`repeat` + const-`if` cover ~90%) - **DONE 2026-06-30** (branch `phase-2-default-and-const-if`, spec v0.2.17)
- [ ] `count_ones`-style builtins (cheap version of 2.2)
- [x] **`clog2` const-builtin** (noted in `phase-4-ecosystem.md` stdlib +
      `phase-1.5-simulator.md`) - **DONE 2026-06-27** (branch
      `feat/clog2-const-builtin`, spec/02 section 1.8 v0.2.13): exposes the ceil-log2
      the compiler already computed for enum widths as a user-facing
      **compile-time** builtin (alongside `min`/`max`/`abs`), one shared
      `clog2_bits` so enum + `clog2` widths can't drift. Reused E0202/E0407 (no
      new codes). `clog2(literal/const)` folds; `clog2(PARAM)` in a **body**
      width lowers to an injected Verilog-2005 `clog2` constant function so the
      width tracks a parameter override (Icarus-validated: `iverilog -g2005` +
      `DEPTH=5` override sim). Only a `clog2(PARAM)` in a **port** width errors
      (the body function can't reach the header). Stdlib `Fifo` refactored
      `AW` → `DEPTH` (`bits[clog2(DEPTH)]` pointers) across all four flavors +
      the pure-Tamil twin, with a **generalized wrap** (`+% 1`, else `DEPTH-1`
      to 0) so any `DEPTH >= 1` works - not just powers of two; goldens
      regenerated, Icarus differential green, `DEPTH=5` sim verified
- [ ] `pipeline(stages = N)` (salvaged from 6.1) - inserts N register stages +
      vendor retiming attribute; never promises Fmax
      (design: [`phase-2-pipeline-stages.md`](phase-2-pipeline-stages.md))
- [ ] **`prove` blocks** (6.3) - emit SystemVerilog assertions + drive
      SymbiYosys (never in-house SMT; the Icarus lean-on-tools pattern)
- [ ] Prove-backed shared-resource access (1.1 via 6.3) - checker accepts a
      guarded double-drive once the user-stated exclusion property is proved

#### section 8 additive ideas (deep triage 2026-06-13, `language_plan.md` section 9)

All edition-safe (no freeze pressure); 8.9/8.10 already shipped in Phase 1, the
rest land here or in Phase 4. Reserve `fixed`/`requires`/`ensures` is done; spec
section + Decision block still required before code, same as above.

- [ ] **Elm-style didactic errors** (8.1, Tier 2 - **incremental/ongoing**, IS
      the G1 promise) - Phase 1 shipped the base (E-codes + `help:`); extend
      `Diag` toward full "teaching errors" plus a long-form `mimz explain` for
      each code. ASCII hardware diagrams must depict real hardware (honesty). No
      freeze pressure; improve as codes are added
- [ ] **Native fixed-point `fixed[N, F]`** (8.3) - highest standalone DSP/edu
      value; integer adders/multipliers under the hood, compiler aligns radix
      points. Needs float literals + a rounding/overflow spec section (the
      honest part). Keyword `fixed` reserved
- [ ] **Contracts `requires` / `ensures`** (8.2, after `prove`) - caller-side
      `requires` (e.g. compile-time div-by-zero) is the high-value half; rides
      the `prove`/SymbiYosys backend. Keywords `requires`/`ensures` reserved
- [ ] Struct/bundle update `State { active: 1, ..old }` (8.8, after bundles) -
      named base stays honest; low risk
- [ ] Spread `..bus` module wiring (8.7, after bundles) - allow only spreading a
      **declared interface type** so connectivity stays greppable (rank-1
      honesty tension otherwise)
- [ ] Pipe `|>` (8.6, **parked**) - blocked on callables (only builtins exist,
      E1110) and a 2nd way to write calls (G1 one-way); revisit once extension
      functions land
- [ ] **Port-declaration grouping** `in { a, b, c: bits[8] }` (external review
      2026-06-26, `language_plan.md` section 11 item 6) - **DECISION-PENDING, not
      committed.** Mechanically trivial parser sugar (desugars to N separate port
      decls; additive, edition-safe, zero freeze cost), but it is a second surface
      for a declaration that already has one → **needs a G1 ruling** (same basis
      ternary `?:` / range-slice were rejected) before any code (R13). Same gate
      applies to the expression-level `let … in …` sliver of review item 2

### G5 security features (constitution goals since spec/01 v0.3)

- [ ] **`secret`/`declassify` explicit-flow taint pass** - SecVerilog lattice
      model in a checker pass; error when secret reaches a public out or
      unlabelled storage; timing side channels explicitly out of scope
      (`docs/Ideas/language_plan.md` 6.2, spec/01 G5)
- [ ] **`system_fault` sticky-fault network v1** - sticky fault reg +
      `FAULT_OUT` pin + safe-state mux on declared outputs + lockout until
      cold reset; plain synthesizable logic, no clock gating (clock-stop
      stays parked). Sim side lands earlier in Phase 1.5 (4.3, spec/01 G5)

### Verification layer (deferred, revisitable - NOT a rejection)

From the HDL gap analysis (`docs/Ideas/language_plan.md` section 10, 2026-06-15).

SV-style DV - `class`/OOP, `rand`/constraints, functional coverage
(covergroup/coverpoint/cross), concurrent (SVA) assertions, `fork/join`,
dynamic/associative arrays, queues - is **not** in the synthesizable language but
is **kept open as a future co-goal** (user intent 2026-06-15: include verification
logic later if needed).

It belongs to a fenced **verification layer** that rides the **simulator track**
(Phase 1.5+) and the **`prove`** track, never synthesized - the same fence as
today's `test` blocks. Pursuing the heavy DV pieces is a deliberate **spec/01
co-goal amendment** once the simulator is mature.

Build the already-mapped substitutes first:

- `test`/`tick`/`expect` (have),
- `sim::*` asserts (Phase 1.5),
- `prove` → SymbiYosys (above),
- `requires`/`ensures` (above).

## Milestone

`mimz build blink.mimz --target ice40` produces a verified bitstream through
the open toolchain (LED demo on real hardware as soon as a board exists).

## Exit criteria

1. IR documented in `docs/architecture.md` + a spec addendum. **✅ Met
   2026-10-02** - `spec/07-ir.md` (IR v1 contract).
2. All examples lower to IR, pass IR validation, and survive optimizer passes
   with simulation-equivalent behavior (differential suite extended to IR level).
3. Real-hardware demo reproducible from README instructions.

## Risks / notes

- **Own logic synthesis is research-grade** - that is why this phase rides on
  Yosys for techmapping. Building our own mapper moves to Phase 3+ and only if
  still desired then.
- IR design decisions are the highest-leverage decisions of the project after
  the grammar - every one gets a Decision block in the log.
