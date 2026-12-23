# mimz v0.3.0 - Wingless Butterfly

<!--
  RELEASE NOTES - the release pipeline reads this file:
    • line 1 (this `#` heading) → the GitHub Release TITLE
    • everything below          → the Release BODY (markdown)
  REWRITE this file for every release (new title + new notes), then tag.
  The longer human history lives in CHANGELOG.md; this is the per-release blurb.
-->

The third release of **Min-Mozhi (மின்மொழி)** - a modern, safe-by-default HDL,
built to teach digital design, and a Tamil-rooted one. Min-Mozhi now has its own
IR and can take a design all the way to an iCE40 bitstream.

**Language edition:** Wingless Butterfly (`wingless-butterfly-2026-1`),
unchanged.

> **The synthesis flow is beta and has not yet run on a real board.** It is
> validated in simulation only. If you
> have an iCEBreaker, a
> [hardware test report](https://github.com/Naveen2070/min-mozhi/issues/150)
> would help a lot.

## Highlights

- **`mimz build`** - design to iCE40 bitstream through Yosys, nextpnr and
  icepack (needs the OSS CAD Suite). Yosys reads a JSON netlist by default;
  `--netlist verilog` is the alternative.
- **`mimz ir`** - inspect the intermediate representation and what the
  optimizer did to it.
- **Wire type inference** - `wire sum = a + b`, no type needed where it is
  clear from earlier signals.
- **`pipeline(expr, stages = N, clock = clk)`** - delay a value by N cycles.
  The Tanglish and Tamil spellings of the keyword are provisional.

## Fixed

Mismatches between `mimz sim` and the emitted Verilog (constant `if`/`match`
branch widths, `0 - 1` style constants, `~` in wider positions, payload-less
enum variants, per-module reset), a file-level enum
that produced Verilog which did not elaborate, and programs the checker wrongly
accepted.

## May break existing code

These now fail to compile; each used to produce broken hardware:

- an omitted `clock`/`reset` with no same-named parent signal (`E0304`);
- a constant read of an instance-array slot that does not exist, or one indexed
  by a parameter (`E0415`).

Building from source now needs **Rust 1.93**.

## Known issues

- **A module with a width parameter can compile to wrong Verilog when an
  instance overrides it.** An expression such as `(p +% 1) >> 1` or
  `~(p +% 1)` on a `bits[N]` signal uses a temporary wire sized from the
  default `N`, with no warning (BUG-99). `mimz sim` is right. Until it is fixed,
  assign the inner result to a named `wire x: bits[N]` first.
- A port, `fn` parameter or `let` named like a file `const` is compiled as the
  constant (BUG-106). Rename one of them.
- `mimz sim` rejects a signed value plus a positive literal (BUG-107), and
  cannot read a bit with a runtime index, `b[k]` (BUG-100).
- `mimz build` allows one write per memory per clock edge.
- `mimz build` targets iCE40 only, `--freq` is its only timing control, and it
  does not flash the board.
- Width rules are still implemented separately in the checker, emitter and
  simulator, next to the new IR
  ([GAP-1](https://github.com/Naveen2070/min-mozhi/blob/v0.3.0/docs/audit/gaps.md), partly resolved).
- `mimz sim` is two-state: no X/Z, no tri-state.
- No division operator, attributes or type generics.
- `mem` lowers to an `initial` block: FPGA-only and not resettable (BUG-32).
- Open compile-time limits: BUG-10 (bundle-typed `fn` returns), BUG-12,
  BUG-38, BUG-39, BUG-74 and BUG-75. See
  [the bug index](https://github.com/Naveen2070/min-mozhi/blob/v0.3.0/docs/audit/bugs.md).
- The Linux (musl) binary ships without `mimz test --emulate`; build from
  source for that.

## Install

Download the archive for your platform below, verify it against `SHA256SUMS`,
and put `mimz` on your `PATH`. Binaries are **unsigned** - see `UNSIGNED.txt`
in the archive. Or build from source with `cargo build --release`.

See [CHANGELOG.md](https://github.com/Naveen2070/min-mozhi/blob/v0.3.0/CHANGELOG.md) for the complete change list.
