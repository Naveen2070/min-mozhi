# mimz v0.3.2 - Wingless Butterfly

<!--
  RELEASE NOTES - the release pipeline reads this file:
    • line 1 (this `#` heading) → the GitHub Release TITLE
    • everything below          → the Release BODY (markdown)
  REWRITE this file for every release (new title + new notes), then tag.
  Push the tag ONLY. Do not publish the release on the website: a published
  release is immutable and the pipeline cannot add the downloads to it.
  The longer human history lives in CHANGELOG.md; this is the per-release blurb.
-->

A patch release for **Min-Mozhi (மின்மொழி)**. It fixes cases where
`mimz compile` gave Verilog that behaved differently from `mimz sim`, with no
warning. **If you use 0.3.0 or earlier, upgrade and recompile.**

This replaces v0.3.1, which has the same fixes but no downloads.

**Language edition:** Wingless Butterfly (`wingless-butterfly-2026-1`),
unchanged.

## Fixed

- `match` on a computed value, such as `match (b +% 1)`, could miss an arm.
- A sign-extended value connected to a wider instance port lost its sign.
- A wrapping result kept its carry when its width came from a module parameter,
  such as `extend(b[K:0] +% 1, 8)`.
- A negation lost its extra bit inside a cast, shift, concatenation or `match`,
  such as `unsigned(-a)`.

## May break existing code

- A port, signal, module parameter or `fn` binding may no longer share the name
  of a file `const`. It is now error `E0005`; rename one of the two. The
  compiled Verilog used the constant in its place.

## Known issues

- A signal named like a Verilog reserved word, such as `small`, gives Verilog
  that does not compile (BUG-116). Rename it.
- `mimz sim` rejects a signed value plus a positive literal (BUG-107), and
  cannot read a bit with a runtime index, `b[k]` (BUG-100).
- `mimz compile` stops on a module parameter inside `{..}`, such as
  `{x, min(b, K)}` (BUG-109), on a payload argument that wraps,
  `Pk.Rd(a +% 1)` (BUG-103), and on a signal named like an enum constant
  (BUG-101).
- **`mimz build` is beta and has not yet run on a real board.** It targets iCE40
  only, allows one write per memory per clock edge, has `--freq` as its only
  timing control and does not flash the board. If you have an iCEBreaker, a
  [hardware test report](https://github.com/Naveen2070/min-mozhi/issues/150)
  would help a lot.
- `mimz sim` is two-state: no X/Z, no tri-state.
- No division operator, attributes or type generics.
- `mem` lowers to an `initial` block: FPGA-only and not resettable (BUG-32).
- Open compile-time limits: BUG-10 (bundle-typed `fn` returns), BUG-12,
  BUG-38, BUG-39, BUG-74 and BUG-75. See
  [the bug index](https://github.com/Naveen2070/min-mozhi/blob/v0.3.2/docs/audit/bugs.md).
- The Linux (musl) binary ships without `mimz test --emulate`; build from
  source for that.

## Install

Download the archive for your platform below, verify it against `SHA256SUMS`,
and put `mimz` on your `PATH`. Binaries are **unsigned** - see `UNSIGNED.txt`
in the archive. Or build from source with `cargo build --release` (Rust 1.93).

See [CHANGELOG.md](https://github.com/Naveen2070/min-mozhi/blob/v0.3.2/CHANGELOG.md) for the complete change list.
