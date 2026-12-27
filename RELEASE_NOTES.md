# mimz v0.4.0 - Wingless Butterfly

<!--
  RELEASE NOTES - the release pipeline reads this file:
    • line 1 (this `#` heading) → the GitHub Release TITLE
    • everything below          → the Release BODY (markdown)
  REWRITE this file for every release (new title + new notes), then tag.
  Push the tag ONLY. Do not publish the release on the website: a published
  release is immutable and the pipeline cannot add the downloads to it.
  The longer human history lives in CHANGELOG.md; this is the per-release blurb.
-->

A release of **Min-Mozhi (மின்மொழி)**. It fixes a case where `mimz compile`
gave Verilog that behaved differently from `mimz sim`, with no warning.
**Upgrade and recompile.** Read "May break existing code" first.

**Language edition:** Wingless Butterfly (`wingless-butterfly-2026-1`),
unchanged.

## May break existing code

- `mimz compile` adds a `_` to a name that Verilog or SystemVerilog reserves:
  `small` becomes `small_`, and `logic` becomes `logic_`. Connect to the new
  name from your own Verilog. Pins of an `extern module` are unchanged.
- A `reg` reset or `mem` initial value may no longer read a signal. It is now
  error `E0201`. Such a design never simulated, and its Verilog had no fixed
  power-on value.

## Fixed

- **Wrong hardware:** `extend` of a named constant or module parameter was 32
  bits wide in the Verilog, so `~` and `>>` around it gave wrong values.
- A signal named like a reserved word gave Verilog that did not compile.
- `mimz compile` accepts `{ a, extend(K, 4) }` with a named constant.
- `mimz sim` accepts any constant reset or initial value, including
  concatenations, `extend`, `fn` calls and enum payloads.
- `mimz sim` accepts a constant next to a `signed` value, as in `a + 5`.
- `mimz translate --order` no longer changes the circuit of `(~a)[0]`, or gives
  output that does not parse.

## Known issues

- `mimz sim` cannot read a bit with a runtime index, `b[k]` (BUG-100).
- `mimz compile` stops on a module parameter inside `{..}`, such as
  `{x, min(b, K)}` (BUG-109), and on a signal named like an enum constant
  (BUG-101).
- Verilog that does not compile: a payload argument that wraps,
  `Pk.Rd(a +% 1)` (BUG-103), and `extend` of a named constant to a parameter
  width (BUG-122).
- **`mimz build` is beta and has not yet run on a real board.** It targets iCE40
  only, allows one write per memory per clock edge, has `--freq` as its only
  timing control and does not flash the board. If you have an iCEBreaker, a
  [hardware test report](https://github.com/Naveen2070/min-mozhi/issues/150)
  would help a lot.
- `mimz sim` is two-state: no X/Z, no tri-state.
- No division operator, attributes or type generics.
- `mem` lowers to an `initial` block: FPGA-only and not resettable (BUG-32).
- Open limits: BUG-10 (bundle-typed `fn` returns), BUG-12, BUG-38, BUG-74 and
  BUG-113. See
  [the bug index](https://github.com/Naveen2070/min-mozhi/blob/v0.4.0/docs/audit/bugs.md).
- The Linux (musl) binary ships without `mimz test --emulate`; build from
  source for that.

## Install

Download the archive for your platform below, verify it against `SHA256SUMS`,
and put `mimz` on your `PATH`. Binaries are **unsigned** - see `UNSIGNED.txt`
in the archive. Or build from source with `cargo build --release` (Rust 1.93).

See [CHANGELOG.md](https://github.com/Naveen2070/min-mozhi/blob/v0.4.0/CHANGELOG.md) for the complete change list.
