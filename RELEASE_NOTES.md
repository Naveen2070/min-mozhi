# mimz v0.4.1 - Wingless Butterfly

<!--
  RELEASE NOTES - the release pipeline reads this file:
    • line 1 (this `#` heading) → the GitHub Release TITLE
    • everything below          → the Release BODY (markdown)
  REWRITE this file for every release (new title + new notes), then tag.
  Push the tag ONLY. Do not publish the release on the website: a published
  release is immutable and the pipeline cannot add the downloads to it.
  The longer human history lives in CHANGELOG.md; this is the per-release blurb.
-->

A safety release of **Min-Mozhi (மின்மொழி)**. It closes ways around the clock,
loop and driver checks, and fixes cases where `mimz compile` gave wrong
hardware with no warning. **Upgrade and recompile.** Read "May break existing
code" first.

**Language edition:** Wingless Butterfly (`wingless-butterfly-2026-1`),
unchanged.

## May break existing code

Each of these now fails `mimz check` because the hardware was wrong:

- A clock crossing or combinational loop hidden behind a bundle field,
  `const if`, `sync loop` or synchronizer expression.
- A child module that leaves bits undriven, or drives them twice, only with
  non-default parameters.
- A second `reset` that no instance uses (new error `E0305`).
- A `loop`, `repeat` or `foreach` variable named like a signal, holding a value
  too wide for its target. It was cut short.
- A `fn` `let` inside a loop named like both the loop variable and an outer
  binding (E0813).
- A `sync loop` that starts below zero or has an empty range (E0201). It ran
  the wrong number of cycles.
- An enum payload sized by a module `const` that gets or gives a value of
  another width. It was not checked.
- A `=` drive at a runtime index, such as `q[a] = d` (`E0201`).
- An array argument to a `fn` with elements wider than, or signed differently
  from, the parameter. They were silently truncated.
- Inside an `if` or loop, a `fn` `let` that re-binds an outer name with another
  signedness, or a `let` whose width follows the loop variable (`E0813`).
- In a `fn`, a `foreach` over a name that a `let` or an outer element has taken
  (`E0417`), a `let` in an `if` or loop that changes an outer name into another
  kind of array or value (`E0813`), and `let v = w` copying a whole array
  (`E0414`).
- A constant `let` that a branch or loop re-binds, mixed with another width or a
  `signed` value. Write its type: `let k = signed(extend(5, 8))`.

## Fixed

- **Wrong hardware:** constants beside narrower or `signed` signals, `&a`, `|a`,
  `^a` and `!a` in wider expressions, `signed` shifts, and runtime indexes past
  the end.
- **Wrong hardware:** an imported `fn` took the importing file's constant or
  parameter of the same name.
- A generated testbench with several tests could hide a later failure.
- A `fn` named like a signal gave invalid Verilog.
- **Wrong hardware:** in a `fn`, a `signed` `let` was unsigned, and a `let` or
  `foreach` name reused at another width was cut to the first one's.
- **Wrong hardware:** enum payloads, a constant `let` beside a `signed` value,
  imported enum and bundle widths, and `v[i]` of an array inside a `fn`.
- `mimz test` gave wrong values for some arithmetic on a loop variable, and
  never ran a loop that starts below zero.
- A `match` binding named like a `const` or loop variable gave wrong hardware
  in an index or a condition.
- A `fn` can build, hold, take and return an enum value.
- A second `async reset` made the other registers asynchronous.
- Bundle and `?` registers, `let { }`, and bundle literals on instance ports
  build.
- Enums sized by a parameter have the right width in every instance.
- Testbenches work with bundle and enum ports, and a test can name an enum
  variant.
- `mimz sim` and `mimz eval` handle runtime bit indexes and enum variants.

## Known issues

- `expect` with a `match` on an enum port is false in `mimz test` (BUG-216).
- `mimz test` can read a parametric bundle at its default width; the Verilog
  is right (BUG-220).
- A bundle register whose parameter default names an earlier parameter can be
  too narrow when the module reuses that name (BUG-225).
- `>>` on a `signed` field of a bundle port shifts in zeros in the Verilog
  (BUG-224).
- `mimz test` cannot read an instance array with a clocked loop variable
  (BUG-211).
- A `fn` cannot return a bundle (BUG-10).
- A `fn` with no parameters gives Verilog that does not build (BUG-176).
- `mem` lowers to an `initial` block: FPGA-only and not resettable (BUG-32).
  ASIC support is planned for 0.5.0.
- Several hazards are not checked yet, such as a clock crossing through an
  instance output (GAP-28).
- **`mimz build` is beta and has not yet run on a real board.** It targets iCE40
  only, allows one write per memory per clock edge, has `--freq` as its only
  timing control and does not flash the board. Use Yosys 0.69 or later. If you
  have an iCEBreaker, a
  [hardware test report](https://github.com/Naveen2070/min-mozhi/issues/150)
  would help a lot.
- `mimz sim` is two-state: no X/Z, no tri-state.
- No division operator, attributes or type generics.
- The Linux (musl) binary ships without `mimz test --emulate`; build from
  source for that.
- See
  [the bug index](https://github.com/Naveen2070/min-mozhi/blob/v0.4.1/docs/audit/bugs.md).

## Install

Download the archive for your platform below, verify it against `SHA256SUMS`,
and put `mimz` on your `PATH`. Binaries are **unsigned** - see `UNSIGNED.txt`
in the archive. Or build from source with `cargo build --release` (Rust 1.93).

See [CHANGELOG.md](https://github.com/Naveen2070/min-mozhi/blob/v0.4.1/CHANGELOG.md) for the complete change list.
