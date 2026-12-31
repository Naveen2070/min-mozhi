# 13 - Tooling modules (`explain`, `translate`, `pretty`, `morph`, `sim`, `config`, `version`, `analysis`) + operational commands

Lib modules that **consume** the pipeline rather than forming a stage in
it. Each is the lib-backed core of one CLI subcommand, kept in the library (not
`main.rs`) so editors over the LSP and the future WASM playground reuse them.
`explain`/`translate`/`sim` landed 2026-06-13 as the "quick wins" block
(`docs/Ideas/language_plan.md` section 9 / `docs/plan/`): incremental,
edition-safe, and each a down-payment on a later phase.

## `explain` (`crates/mimz-core/src/explain.rs`) - `mimz explain <CODE>`

The classroom version of every diagnostic. The one-line `help:` on a `Diag`
says how to fix an error in the moment (spec/01 G1); `explain` gives the long
form: what the rule is, why silicon needs it, the corrected shape, and a small
honest ASCII diagram where it helps. This is the incremental build-out of idea
8.1 (Elm-style didactic errors).

- `explain(code) -> Option<&'static str>` - case-insensitive, trims; `None` for
  an unknown code (the CLI then lists the valid ones).
- `codes()` - every code with an entry, in catalog order.
- Keyed off the stable E-codes (catalogs: [`11-checker.md`](11-checker.md) for
  E0xxx, [`06-diagnostics.md`](06-diagnostics.md) for lexer E10xx / parser
  E11xx / loader E12xx). A unit test pins every `diag::ALL_CHECKER_CODES` entry
  to a row, so a new checker code cannot ship without its explanation - the same
  docs-sync spirit as the error-fixture guard in `tests/errors.rs`.

## `translate` (`crates/mimz-core/src/translate.rs`) - `mimz translate --to <flavor>`

Reskins a file's KEYWORDS into another language flavor (english / tanglish /
tamil), losslessly. This is the flavor-only half of `spec/04`'s `translate`; the
natural Tamil WORD-ORDER half (`--order code|thamizh`) lives in `pretty` below.

- Mechanism: re-lex, copy the source verbatim, and substitute **only** keyword
  token spans with the target column's canonical spelling (via the reverse
  `Kw → spellings` map `keywords::KeywordTable::canonical`). Comments, layout,
  identifiers, and numbers are untouched - lossless by construction - and any
  accepted alias (e.g. `include`) normalizes to its canonical spelling.
- Oracle: the `examples/{english,tanglish,tamil}/` folders are byte-identical
  keyword-swaps (R9), so `tests/translate.rs` checks that translating one
  flavor reproduces another at the token level, and that round-trips are
  byte-identical (modulo alias canonicalization).
- NOTE: tanglish/tamil targets use the FINALIZED keyword set v1 (native-speaker
  review closed in Phase 0; lang/keywords.toml header).
- **`--romanize-names` (opt-in):** also rewrites non-ASCII (Tamil) IDENTIFIERS to
  readable Latin, reusing the emitter's `romanize` (`கணக்கி` → `kannakki`) with
  the same `_2`/`_3` uniquing so a romanization never shadows an ASCII name or
  re-lexes as a keyword (`build_rename_map`). This is **one-way** -
  transliteration can't be inverted by rule - so it is OFF by default and the
  lossless round-trip contract only holds with it off. Applies to the
  keyword-only reskin (ignored, with a warning, under `--order`). Validated in
  `tests/translate.rs` over the `examples/tamil-pure/` showcase, including the
  invariant that romanizing-then-compiling matches compiling the original.
- **`--romanize-names` is reversible via a sidecar name-map.** With `-o <out>`,
  romanizing also writes `<out>.names.json` - a per-file [`NameMap`] (`{ version,
names }`, `romanized → original Tamil`, capturing the `_2`/`_3` uniquing).
  `restore_with_map` reads it on a reverse run and restores the exact Tamil
  identifiers, so `Tamil → Latin → Tamil` is byte-for-byte lossless for
  whitespace-separated code (the whole `examples/tamil-pure/` corpus)
  (`romanize_with_map` + `restore_with_map` share the `reskin` span-walk).
  **Boundary guard (2026-06-15):** Tamil script can be the ONLY separator between
  a numeric literal and a following keyword/identifier (`42தொகுதி`, `42கணக்கி`);
  reskinning to ASCII would glue them into an unlexable lexeme (`42module`,
  `42kannakki`), so `reskin` inserts a single separating space there. Such input
  round-trips token-equivalent but gains that space (not byte-identical) - caught
  by a deterministic fuzz audit and locked by a regression test in
  `tests/translate.rs`.
  Per-file, not central: the uniquing is per-file and the same Latin name can mean
  different Tamil words in different files. Without `-o` (stdout) no map is written
  and the CLI says so. `--names-map` and `--romanize-names` are opposite
  directions - using both is an error. The map carries a `version`; `load_name_map`
  rejects a map whose version this build does not understand with a clean error
  (fail closed, never mis-restore).
- **Auto-discovery (no flag needed).** A reverse reskin auto-loads the
  `<input>.names.json` sidecar when it sits next to the file - so
  `mimz translate k.mimz --to tamil` restores names with no `--names-map`. An
  explicit `--names-map <path>` overrides the discovered path; `--no-names-map`
  (or `[translate] names_map = "off"` in `mimz.toml`) disables it; `--order` and
  `--romanize-names` runs never auto-restore. The CLI prints a `note:` when it
  auto-loads a map.
- **`mimz fmt` rides this too.** The `fmt` subcommand (`fmt_file` in `commands/fmt.rs`)
  is `translate` pointed at a file in place: it normalizes every keyword to one
  flavor (default = the file's `morph::majority_flavor`, `--to` overrides),
  losslessly. `--strict` reports a mixed-flavor file (`morph::flavors_used`) and
  exits non-zero, still writing the fix. Word-ORDER reformatting stays with
  `--order` (the `pretty` path) - it is not lossless, so `fmt` does not use it.

## `pretty` (`crates/mimz-core/src/pretty/`) - `mimz translate --order code|thamizh`

The word-ORDER half of `translate` (`spec/04` section 3, Phase 1.8). Where `translate`
re-spells keyword tokens, `pretty` re-emits the **AST** as Min-Mozhi source, so
it can move clause heads between the two word orders: `on rise(clk)` ⇄
`rise(clk) on`, `if c { }` ⇄ `c if { }`, `match e { }` ⇄ `e match { }`. Flavor
(from `translate`'s `TABLE.canonical`) and order compose freely, so
`--order thamizh --to tamil` yields natural-word-order Tamil. A thamizh-order
output gets a leading `syntax thamizh` directive so it re-parses.

- `pretty_print(&File, Flavor, Order) -> String`; `Order` is a public mirror of
  the parser's `pub(crate) Profile`. The order-sensitive forms are `OnBlock` /
  `SeqStmt::If` / `IfExpr` / `Match` and - since Phase 1.5 B7 - the **test header**
  (`TestDecl`: `M(args) kaaga "…" sodhanai { }` in thamizh order); the test-block
  `if` stays code-order. That completes all five word-order flips of the engine.
- **Canonical, not trivia-preserving (the key contrast with `translate`).** The
  AST carries no comments and no original layout, so the output is reformatted
  and **comments are dropped** - it is NOT byte-identical to the input. The
  contract is semantic: the output compiles to byte-identical Verilog and
  re-parses to the same AST. So `--to` alone stays lossless; `--order` re-emits.
- Parentheses are printed only where the tree needs them (`BinOp::precedence`),
  so the output re-parses identically and nests no deeper than the input;
  `match` arms print one per line (the parser separates arms by newlines, not
  commas).
- Oracle (`tests/translate.rs`): for every example × flavor × order, the printed
  source compiles to the same Verilog as the original, and the printer is
  idempotent (a stable canonical form). The committed
  `tests/fixtures/grammar/traffic_light_tamil.thamizh.mimz` (generated by this
  tool) is a human-readable validation artifact.

## `morph` (`crates/mimz-core/src/morph.rs`) - error-language selection + Tamil inflection

The "which language is this error in, and how do its identifiers inflect?" half
of the grammar engine (`spec/04` section 5, Phase 1.8). Two concerns, one module:

- **Selection.** `majority_flavor(tokens)` counts a file's keyword flavors (only
  keywords carry a `Flavor`); `effective_lang(cli, tokens)` lets a `--lang`
  override win, else uses the majority. Ties / keyword-free files default to
  English. This is spec/03's rule: errors render in the flavor the file
  predominantly uses, `--lang` overrides. `check`/`compile`/`eval` resolve it
  once and thread the `Flavor` into the human render path.
- **Inflection.** The four Tamil case suffixes (வேற்றுமை உருபுகள் -ஐ/-க்கு/-இல்/
  -ஆல்) are DATA in `lang/case_suffixes.toml` (the lang/keywords.toml doctrine - review
  edits the table, not the code); `inflect(name, case, flavor)` attaches one.
  This is "a suffix lookup table plus sandhi rules, not NLP" (spec/04 section 5).

- **Additive, English-fallback (the load-bearing contract).** The ~36 inline
  English `self.err()` messages are NOT touched. `localized_msg(diag, src,
flavor)` looks up a localized template for the diagnostic's E-code and, only if
  one exists for that flavor, returns it (interpolating the span-underlined
  identifier through `inflect`); otherwise the renderer keeps the English `msg`
  verbatim. So uncovered codes are byte-identical to before - proven by
  `tests/morph.rs::uncovered_code_is_identical_across_languages`. JSON diagnostics
  stay English (the machine contract in `06-diagnostics.md` is unchanged).
- **Native-speaker-authored (decision C3 ratified, 2026-06-15).** The localized
  catalog (`MESSAGES`, loaded once via `LazyLock` from `lang/messages.toml`) and the
  sandhi rules in `lang/case_suffixes.toml` came from native-speaker review - no longer
  a stub, no longer PROVISIONAL. `MESSAGES` localizes **34 of 75 checker codes**
  (`diag::ALL_CHECKER_CODES`); E0403/E0404/E0405 are deferred (each emits many distinct message shapes - English
  kept, the Tamil drafts preserved as comments in `lang/messages.toml`). Templates also
  interpolate **structured args** the checker attaches via `Diag::with_arg`
  (`Checker::err_args`): `{expected}/{found}` (E0401), `{op}/{lhs}/{rhs}` (E0402),
  `{first}/{second}` (E0408), `{type}` (E0601). A leftover `{` in a rendered
  template forces the English fallback, so a typo'd placeholder fails safe (guarded
  by `tests/morph.rs::message_catalog_placeholders_are_known_tokens`).
- **Consumers.** `check`/`compile`/`eval` (`--lang`) and the **LSP** all localize
  through `morph::localized_msg` with `majority_flavor` - editors get the same
  flavored diagnostics as the CLI (`src/lsp.rs` `to_lsp`). JSON output stays
  English (machine contract).

## `sim` (`crates/mimz-sim/src/sim/`) - `mimz eval` / `mimz sim` / `mimz test` (Phase 1.5, complete)

The simulator. Phase 1.5 is **feature-complete** (B1–B8 + full parity C1–C4):
the combinational evaluator behind `mimz eval`, the event-driven kernel behind
`mimz sim` / `mimz test`, VCD + console-trace output, and the `test`-block
runner. The `crates/mimz-sim/src/sim/` directory:

| File         | Owns                                                                                                                                                                                                                                                                                                                                                    |
| ------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `mod.rs`     | the module tree + the shared overview                                                                                                                                                                                                                                                                                                                   |
| `diag.rs`    | the `S0xxx` runtime-diagnostic code catalog (`ALL_SIM_CODES`) - see below                                                                                                                                                                                                                                                                               |
| `value/`     | the 2-state value model + expression evaluator (a `Resolver` trait both engines implement); split into `mod.rs` (the evaluator itself), `binary.rs` (binary-op semantics), `fn_eval.rs` (user-defined `fn` calls)                                                                                                                                       |
| `comb.rs`    | the combinational evaluator (`eval_outputs`) behind `mimz eval`                                                                                                                                                                                                                                                                                         |
| `elaborate/` | `elaborate_project` flattening (instances, `repeat`, enums) + the `Rw` rewriter → a `Design`; split into `mod.rs` (entry points + `Design`), `module.rs` (per-module worklist), `instance.rs` (`flatten_instance`), `registry.rs` (module/bundle/enum/func lookup), `rewrite.rs` (`Rw`, enum/bundle-field rewriting), `bundle.rs` (bundle-type helpers) |
| `kernel.rs`  | the event-driven, two-phase commit kernel that interprets a `Design`                                                                                                                                                                                                                                                                                    |
| `run.rs`     | the default stimulus + `comb_run` per-vector settle; the `MAX_SIM_CYCLES`/`MAX_SWEEP_VECTORS` bounds                                                                                                                                                                                                                                                    |
| `vcd.rs`     | the hand-written 2-state VCD writer                                                                                                                                                                                                                                                                                                                     |
| `trace.rs`   | the console trace table (`--trace` / `--trace=changes`)                                                                                                                                                                                                                                                                                                 |
| `harness/`   | the `test`-block runner (`drive`/`tick`/`expect`/`if`) behind `mimz test`; `mod.rs` (the runner) + `tests.rs`                                                                                                                                                                                                                                           |
| `host.rs`    | `EmulationHost` trait - the abstract seam to `src/emulate/`'s peripherals (see [`14-hardware-emulation.md`](14-hardware-emulation.md))                                                                                                                                                                                                                  |

A constant operand has no type of its own. The evaluator gives it its sibling's
signedness and at least its width, as the checker does (`value/mod.rs`:
`operands`, BUG-107).

- **`mimz eval` (`comb`).** `sim::comb::eval_outputs` interprets a single
  **combinational** module: given a value per input, it computes the outputs by
  walking the AST. Values are unsigned bit-vectors up to 128 bits, carrying a
  width and a signed flag; it honors the spec's width semantics (lossless
  `+ - *` grow, the `+% -% *%` family wraps, slices/concat/`extend`/`trunc`
  resize), so a result matches what the Verilog emitter would produce. A private
  `const_eval` delegates to the checker's hardened `consteval::eval` (single
  source of truth, `checked_*` arithmetic) - the 2026-06-14 audit removed the
  earlier divergent copy (`docs/audit/security.md`, SEC-2). Surface:
  `--in a=3,b=5`, `--module`, `--param`.
- **`mimz sim` (`elaborate` → `kernel` → `run`/`vcd`/`trace`).** `load_project`,
  flatten to a `Design` (folding widths/resets, inlining instances, unrolling
  `repeat`, encoding enum signals by variant index), then run the event-driven
  two-phase kernel under a default stimulus (clocked) or settle one frame per
  input vector (combinational `comb_run`). Emits a GTKWave VCD (`-o`) and/or a
  console trace. `--cycles`/`--sweep` are bounded by `MAX_SIM_CYCLES` /
  `MAX_SWEEP_VECTORS` (`run.rs`, audit SEC-5).
- **`mimz test` (`harness`).** Runs each `test` block (`drive`/`tick`/`expect`/
  `if`) on the kernel, halting a failing `expect` with a teaching message
  (expression source + cycle + each operand's value) and exiting non-zero on any
  failure; `--filter`/`--trace`/`--verbose`/`--signals` supported. The
  `tick`-count is bounded by `MAX_SIM_CYCLES`.
  - **`--emulate`/`--step`** drive a test's `sim{}` blocks through real bound
    peripherals (LED/speaker/UART) instead of no-op simulation, with
    real-time pacing; `--step` single-steps one cycle per Enter press and
    implies `--emulate`. Both auto-degrade to headless/no-op when stdout
    isn't a TTY (CI-safe by default). See
    [`14-hardware-emulation.md`](14-hardware-emulation.md) for the full
    peripheral model.
- This is the engine the 8.5 hardware REPL and the WASM playground will ride on,
  which is why it lives in the lib and stays callable on a single module.
- **Independently judged.** The Layer-3 Icarus differential
  (`tests/icarus.rs::our_simulator_matches_icarus_bit_for_bit`) pits this
  simulator (engine AND VCD waveform) against Icarus bit-for-bit across the whole
  single-file corpus (21 examples).

### `S0xxx` - runtime diagnostic codes (R2, `docs/audit/review-2026-07-17.md`)

A DIFFERENT catalog from the checker's `E0xxx` codes
([`11-checker.md`](11-checker.md)): a checker code fires at COMPILE time,
before a design ever runs; an `S0xxx` code fires at ELABORATION or
EXECUTION time - `mimz sim`/`mimz eval`/`mimz test` gate on the checker
first (the A2 fix), but the simulator's own elaboration and expression
evaluation are unchecked passes over the raw parse tree in their own
right (used directly by the playground/WASM single-source path, and by
anything that calls `mimz-sim`'s API without a `Project`), so they carry
their own stable, spanned, coded diagnostics too. Same stability
contract as `E0xxx`: never renumber, append-only. The catalog constant
(`ALL_SIM_CODES`) lives in `crates/mimz-sim/src/sim/diag.rs`, not
`mimz-core` - `Diag` itself stays a generic, crate-agnostic type; only
the catalog of which codes exist is sim-specific. Every code is
exercised by a fixture in `crates/mimz-sim/tests/sim_errors.rs` (a
completeness guard, `every_sim_code_has_a_fixture_above`, fails if any
code lacks one) - see that test file's own module doc comment for why
it calls straight into `mimz-sim`'s public API instead of mirroring
`tests/errors.rs`'s real-binary-per-fixture shape (most `S0xxx`
conditions are ALSO checker-rejected, so routing a fixture through the
checker gate first would never reach the code it's meant to exercise).

Five ranges by category:

| Range           | Category                  | Fires in                                              |
| --------------- | ------------------------- | ----------------------------------------------------- |
| `S0102`–`S0139` | elaboration/wiring        | `sim/elaborate/*.rs`, `runner.rs`'s import resolution |
| `S0201`–`S0240` | expression evaluation     | `sim/value/*.rs`, `sim/comb.rs`, `sim/kernel.rs`      |
| `S0301`–`S0305` | test-harness control flow | `sim/harness/mod.rs`'s `Run::exec`                    |
| `S0401`–`S0404` | peripheral bind errors    | `sim/harness/mod.rs`'s `TestStmt::Sim` handling       |
| `S0501`         | assertion failures        | `sim/kernel.rs`, `sim/run.rs` (GAP-6)                 |

| Code  | Meaning                                                                                 |
| ----- | --------------------------------------------------------------------------------------- |
| S0102 | ambiguous bare reference (module/extern-module/bundle)                                  |
| S0103 | qualified reference's path doesn't match any `import`                                   |
| S0104 | qualified reference resolved to an import lacking the name                              |
| S0105 | unknown module/extern-module reference (combined lookup miss)                           |
| S0106 | unknown bundle reference                                                                |
| S0109 | instance parameter has no value (no arg, no default)                                    |
| S0112 | instance input port not connected                                                       |
| S0113 | extern-module instance has no simulation model (strict mode)                            |
| S0115 | unknown enum reference (construct/field/pattern)                                        |
| S0116 | enum has no such variant (construct/field/pattern)                                      |
| S0117 | bundle literal in an unsupported expression position                                    |
| S0119 | instance nesting exceeds the max recursion depth                                        |
| S0121 | module parameter has no default and no override was given                               |
| S0122 | unknown enum type in a declared signal's type                                           |
| S0123 | memory has a non-positive depth                                                         |
| S0124 | `repeat` would unroll past the repeat budget                                            |
| S0126 | a `repeat` body item is neither an instance, a drive, a nested `repeat`, nor `const if` |
| S0127 | bundle destructure in a module body is not yet supported                                |
| S0128 | a flattened instance signal collides with an existing signal                            |
| S0129 | a bit-driven signal has no declaration                                                  |
| S0130 | a bit-driven signal's bit position is never driven                                      |
| S0131 | no files to elaborate (defensive; unreachable via real callers)                         |
| S0133 | a clock/reset connection is not a plain signal name                                     |
| S0134 | a bit-indexed drive's index is out of range (0..128)                                    |
| S0135 | a slice-indexed drive's bound is out of range (0..128)                                  |
| S0136 | a slice-indexed drive's bounds are reversed                                             |
| S0137 | std import path must be exactly `std.<module>` (two segments)                           |
| S0138 | unknown standard library module                                                         |
| S0139 | `import` of a non-std module unsupported in single-source mode                          |
| S0201 | unknown signal reference (`Resolver::signal`/`mem_read` boundary)                       |
| S0202 | no `match` arm matched the value                                                        |
| S0203 | concatenation/replication exceeds the max width                                         |
| S0204 | replication count must be at least 1                                                    |
| S0205 | array has no elements to index                                                          |
| S0206 | memory read failed (`Resolver::mem_read` boundary)                                      |
| S0207 | a bit index or slice bound is out of range for the value's width                        |
| S0208 | slice bounds reversed (write `[hi:lo]`, msb first)                                      |
| S0209 | enum-variant / instance-port access not supported by the evaluator                      |
| S0210 | `BundleLit` reached the value evaluator unexpanded                                      |
| S0211 | array literal only valid as a `fn` argument or `let` binding                            |
| S0212 | `EnumConstruct` reached the value evaluator unexpanded                                  |
| S0213 | signal of enum type - not modeled by the simulator                                      |
| S0214 | `Type::Bundle` reached `type_width` unflattened                                         |
| S0215 | `Type::Array` reached `type_width` unexpanded                                           |
| S0216 | width must be at least 1                                                                |
| S0217 | width exceeds the shared maximum                                                        |
| S0218 | no module with the given name in this file                                              |
| S0219 | file defines no module                                                                  |
| S0220 | file defines multiple modules - none picked                                             |
| S0221 | a shift amount cannot be `signed`                                                       |
| S0222 | `??` reached `binary_known` unlowered (see the known-gap note below)                    |
| S0223 | function table unavailable in this evaluation context                                   |
| S0224 | undefined function                                                                      |
| S0225 | array parameter has an invalid (non-positive) length                                    |
| S0226 | function called with too few arguments                                                  |
| S0227 | `loop` would unroll past the repeat budget                                              |
| S0228 | `extend` target narrower than the value's own width                                     |
| S0229 | `clog2` is compile-time only                                                            |
| S0230 | `eval_outputs`: no files (defensive; unreachable via real callers)                      |
| S0231 | module has `reg` state - unsupported by the combinational evaluator                     |
| S0232 | module has an `on` block - unsupported by the combinational evaluator                   |
| S0233 | module instantiates a sub-module - unsupported by the combinational evaluator           |
| S0234 | module uses `repeat` - unsupported by the combinational evaluator                       |
| S0235 | module uses `sync loop` - unsupported by the combinational evaluator                    |
| S0236 | missing value for a declared input                                                      |
| S0237 | signal is never driven                                                                  |
| S0238 | combinational cycle through a signal (also reused by `sim/kernel.rs`)                   |
| S0239 | `Sim::set`: name is not a drivable input/clock/reset                                    |
| S0240 | `+`/`-`/`*` operands disagree on signedness                                             |
| S0301 | `tick(clk, ...)`: `clk` is not a declared clock of this module                          |
| S0302 | `tick(clk, n)`: `n` evaluated negative                                                  |
| S0303 | a tick would exceed the (headless) simulation cycle limit                               |
| S0304 | `sim { speed ... }`: the rate evaluated to zero or negative                             |
| S0305 | a `tick`/`speed` expression is wider than a plain integer                               |
| S0401 | `bind port -> peripheral(...)`: unknown peripheral kind                                 |
| S0402 | bind direction mismatch (port exists, wrong direction)                                  |
| S0403 | no port of the needed direction with that name on the design                            |
| S0404 | the peripheral itself rejected the bind (host-specific reason)                          |
| S0501 | `assert(cond)` / `assert(cond, "msg")` evaluated false (GAP-6)                          |

**Two catalog gaps found and fixed 2026-08-01** (`docs/audit/bugs.md`
BUG-26/BUG-27, filed 2026-07-31): `S0101`'s own "unknown module" arm was
dead code (its only caller always pre-checked the registry before calling
it) - retired from the catalog rather than given an artificial live path,
since a genuinely unknown bare module reference correctly reports through
`S0105` regardless. `S0238`'s own combinational-cycle `Diag` used to lose
its code crossing the `Resolver::signal` trait boundary (re-coded as the
generic `S0201`) - fixed by smuggling the original code through the
bridged `String` (`sim::diag::bridge_code`/`diag_from_bridged`), which
also let `sim/kernel.rs`'s own (previously uncoded) cycle-detection error
reuse `S0238` for the identical condition in the real multi-module
simulator.

**`S0125` retired 2026-08-12** (round-4 plan Task 8, BUG-53's own
check/sim/emit split): "nested `repeat` is not supported" was a real,
reachable condition until the checker's own `no_decls_in_repeat` (E0303)
started treating a nested `repeat` as legal hardware generation - the
simulator's own repeat-body walk was a separate, hand-restricted loop
that hadn't caught up. It now reuses the same recursive walk
`run_worklist`'s `ConstIf` arm already used, so nested `repeat` elaborates
for real and `S0125`'s only emission site is gone; `S0126` (a `repeat`
body item that is neither an instance, a drive, a nested `repeat`, nor
`const if`) is the code that would fire on a genuinely malformed body
today. Same append-only-but-dead-arm reasoning as `S0101`, just because
the FEATURE landed rather than because the arm was always unreachable.
`ALL_SIM_CODES` is `[&str; 79]` - the table above lists every live code.

### Known deferred

| Location                                                         | Issue                                                                         | Why it stays                                                                                                                                                                                                                                       |
| ---------------------------------------------------------------- | ----------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `elaborate/module.rs` - `const_eval(cond, &consts).unwrap_or(0)` | If `const_eval` fails (non-const condition), silently takes the `then` branch | Protected by E0811 in practice - the checker rejects non-const `const if` conditions. If the simulator ever runs standalone without the checker, a non-const condition is a latent mis-evaluation. Fix: propagate the error instead of defaulting. |

## `config` (`src/config.rs`) - `mimz.toml` project defaults

Per-project defaults for CLI flags, so a flag set once for a project need not be
repeated. **Precedence: CLI flag › `mimz.toml` value › built-in default** - the
config only fills in what the command line omitted.

- **Discovery.** `Config::discover` walks up from the input file (canonicalized
  first) to the nearest `mimz.toml`, like `Cargo.toml`/`rustfmt.toml`; the global
  `--config <path>` overrides the search. `Config::resolve(input, explicit)` is
  the entry point used by every subcommand handler in `commands/`; no file found ⇒
  `Config::default()` (all `None`).
- **Format & shape.** TOML (matching `lang/keywords.toml`/`lang/case_suffixes.toml`; the
  machine-written name-map sidecar stays JSON). All fields are `Option`, so
  "absent" is distinct from "set", and the CLI does the
  `cli.or(config).unwrap_or(default)` merge. `deny_unknown_fields` turns a typo'd
  key into an error, not a silent no-op; a malformed file is a clean error
  (user-authored + per-project - unlike the embedded keyword tables, which panic).
- **Keys.** Top-level `lang` (diagnostics language for `check`/`compile`/`eval`);
  `[compile]` `emit_testbench`; `[translate]` `to` / `order` / `romanize_names` / `names_map` (`"auto"` | `"off"`
  - controls the sidecar auto-discovery above); `[fmt]` `to` / `strict`.

```toml
# mimz.toml - CLI flags always override these.
lang = "tamil"

[compile]
emit_testbench = true

[translate]
to             = "tanglish"
romanize_names = false
names_map      = "auto"

[fmt]
strict = true
```

## `version` (`crates/mimz-core/src/version.rs`) - the two version axes

Min-Mozhi has **two independent versions**, the way `rustc 1.x` is distinct from
the Rust `2021` edition; conflating them is the confusion this module removes.

- **Compiler version** - `COMPILER_VERSION` (from `env!("CARGO_PKG_VERSION")`, the
  single crate source). Also stamped into the Verilog header banner.
- **Keyword-set version** - `KEYWORD_SET_VERSION`, cross-checked against the
  `version` field in `lang/keywords.toml` (`KeywordTable::version()`); a unit test
  asserts the two agree, so a keyword-table bump that forgets the constant fails
  CI.
- **Language edition** - an `Edition { variant, year, code }` shown
  `variant-year-code` (e.g. `wingless-butterfly-2026-1`). `EDITION_HISTORY` is a
  `const` table, one row per edition, kept **in source** so the language's history
  is transparent; `current()` returns the last row, and a test asserts it is the
  tail.

`version_block()` renders the uname-style block `mimz --version` prints - the
edition codename on top, then the compiler and edition lines:

```text
Wingless Butterfly
mimz    0.4.1                       (compiler)
edition wingless-butterfly-2026-1   (language)
```

`main.rs` intercepts `--version` to print this block (clap's own `--version`
would prepend the binary name and lose the codename-on-top layout); `-V` keeps
clap's short form. The edition design rationale lives in `spec/06-editions.md`.

## `analysis` (`crates/mimz-core/src/analysis.rs`) + the LSP editor features

The editor-DX layer added 2026-06-25 (`phase-4-lsp-dx`, on top of the
diagnostics-only LSP v0). It rides on the parser's `parse_recover` partial
trees, so it works on half-typed files.

The logic splits cleanly across the lib/bin boundary, the same way `morph`'s
localization does:

- **`crates/mimz-core/src/analysis.rs` (library, pure, async-free)** - reusable by the future
  WASM playground, unit-tested without tower-lsp. All offsets are **bytes**.
  - `build_index(&[LoadedFile]) -> SymbolIndex` - one pass over every file's AST
    collecting a `Symbol` (name, `SymKind`, `file_idx`, defining span, hover
    `render`, enclosing `module_idx`) for each definition. `Error` placeholder
    nodes are skipped at every level (no cascade on broken input).
  - `resolve_at(&index, &files, file_idx, offset) -> Option<usize>` - smallest
    name span covering the cursor (definition **or** use), resolved by scope:
    enclosing module → same module any file → file-level → anywhere. Cross-file,
    in-tree. `test "…" for M { … }` blocks resolve too: the module-under-test
    name and the body's driven inputs / `expect` signals scope to M's ports
    (the cross-file `same_module_any_file` tier carries this).
  - `completions(&index, &files, file_idx, offset) -> Vec<Candidate>` - in-scope
    identifiers (the enclosing module's members + file-level consts/enums + every
    module name) plus keywords in the file's **majority flavor**
    (`morph::majority_flavor` + `KeywordTable::canonical_spellings`); no
    cross-flavor keyword leak. Prefix filtering is left to the editor.
- **`src/lsp.rs` (binary, tower-lsp adapter)** - caches each open document's
  text (`docs: Mutex<HashMap<Url, String>>`, updated on didOpen/didChange/
  didSave), registers `hover` / `definition` / `completion` capabilities, and in
  each handler converts the LSP UTF-16 `Position` to a byte offset (`offset`, the
  inverse of `position`), runs `load_for_features` (parse_recover + the import
  walk, skipping `std.*` virtual imports), then calls the lib and maps the result
  to `Hover` / `Location` / `CompletionItem[]`. A `std:` virtual path yields no
  go-to-def location (no real file URI). **Diagnostics are untouched** - `analyze`
  keeps using the strict `parser::parse` (no checker cascade on half-typed input).

Deferred: dot-member completion (`inst.port`, enum variants after `.`),
flavor-localized hover render (English in v1), `ExprKind::Error` for
expression-level recovery, and `did_close` cache eviction (the doc cache grows
for the session).

- **`crates/mimz-core/src/stdlib.rs` (embedded standard library)** - ships the
  virtual standard library modules (`std.fifo`, `std.pwm`, `std.uart_tx`, `std.seg7`, `std.debouncer`)
  compiled into the binary via `include_str!`. Resolves `import std.<name>` imports in-memory
  without filesystem access; `mimz eject std` can write these out to a project directory.
- **`crates/mimz-core/src/lint.rs` (style and best-practice linter)** - implements
  non-fatal code quality warnings (`W0002` non-snake_case identifiers, `W0003` unused declarations,
  `W0004` unused bundle fields, `W0001` flavor mixing). Runs during `mimz lint` and `mimz check`.

## `ir` (`src/commands/ir.rs`) - `mimz ir`

- check -> `elaborate_project_with_mode(.., SimMode::Lower)` -> `ir::lower` ->
  `validate` ->
  `ir::opt::optimize` -> `validate` -> `print_line`/`print_sexpr`.
- Everything up to the second `validate`, and the failure reports, live in
  `src/commands/ir_pipeline.rs` (`lower_project`, `report`), shared with
  `mimz build` so both commands lower and report identically; `ir.rs` keeps
  only `--stats` and printing.
- `lower` and `optimize` run inside `ir::failure::catch`
  (`crates/mimz-core/src/ir/failure.rs`): a panic becomes a `Failure`
  (stage, `Limitation`/`Internal`, message, panic site, innermost span,
  backtrace with `-d`). One chaining panic hook per process; a thread-local
  span stack fed by guards in `lower_expr`/`lower_expr_sized`.
- `Limitation` = a panic raised through `ir::failure::limitation` (an
  unsupported construct, or the `S0227` loop budget), which sets a
  thread-local flag `catch` reads; everything else, a bare `unimplemented!`
  included, and every optimizer panic, is `Internal`. `--panic` re-raises an
  `Internal` failure (exit 101).
- The span is underlined only for a single-file project: `Span` has no file
  index (gaps.md).
- A `validate` failure after either stage is an internal error.
- `--stats`: per-kind cell counts keyed by the `CellKind` Debug name, lowered
  vs optimized, plus nets and rounds, on stderr so stdout stays IR.
- `SimMode::Lower` builds the same `Design` as `Warn` but skips the
  simulation-only `extern module` warning: `mimz ir` does not simulate, an
  extern instance becomes a `BlackBox` cell.

## Backends (`crates/mimz-core/src/backend/`)

- `backend::verilog::emit(&ir::Module) -> Emitted { text, top, ports }` turns a
  validated, optimized module into one flat Verilog-2005 module, one statement
  per cell. Nothing relies on Verilog's implicit width or sign rules: operands
  are widened explicitly with the signedness `ir::exec` uses (spec/07 section
  6a). Registers are `reg ... = 0`; a `Mem` read of a non-power-of-two depth is
  guarded so it returns `init` past the end; a `BlackBox` is instantiated with
  `#(.PARAM(v))` under its `verilog_name`.
- `backend::legal_name` makes every port, wire and register name legal ASCII
  Verilog (Tamil romanized via `emit_verilog::translit`, keywords suffixed `_`,
  a leading digit prefixed `_`, duplicates numbered). `Emitted::ports` maps each
  IR port name to its Verilog name, so a later pin file can match by either.
- It runs inside `ir::failure::catch(Stage::Emit, ..)`; `limitation` there (for
  example a memory deeper than 2^16 words) is a `Limitation`, like in `Lower`.
- A black box's module name, parameter names and port names are spelled with
  the AST emitter's own allocator (`translit::NameAllocator`: romanized, `_2`
  on a clash). An explicit `= "alias"` name (`CellKind::BlackBox::aliased`) is
  kept verbatim. Two entry points: `emit(&Module)` allocates among the
  extern's own names only (tests, corpus checks, no project);
  `emit_with_names(&Module, &emit_verilog::ProjectNames)` uses the project-wide
  map `emit_verilog::project_names(&asts)` (the same passes as `transliterate`,
  without mutating the ASTs), so the names equal `mimz compile`'s. `mimz build`
  calls the second. A `Not`/`And`/`Or`/`Xor` whose output is wider than its
  operand, and a zero-width port or signed operand, are a `Limitation`.
- Goldens: `tests/ir_verilog_golden.rs` (version banner line stripped).
- Known limits (open sub-gap in `docs/audit/gaps.md`, GAP-27, 2026-10-03): a
  romanized name is not checked against the full Verilog keyword list (the
  AST emitter's reserved set has 24 words), in both emitters. `ir::exec`
  samples an async
  reset only at the clock edge and ignores register edges, so the
  Icarus-vs-`ir::exec` comparison drives inputs, takes one full edge, then
  samples, and leaves out designs that mix rising and falling registers.

## `build` (`src/build/`, `src/commands/build.rs`) - `mimz build`

The pipeline, in `commands/build.rs::build_file` (order matters: every check
that needs no tool runs before tool discovery, so those errors are testable on
a machine without the suite):

1. `ir_pipeline::lower_project` (the same check -> lower -> optimize as
   `mimz ir`).
2. Board: `--board` / `[build] board` -> `build::boards::board` (`E1503` lists
   `boards::names()`).
3. `failure::catch(Stage::Emit, ..)` around `backend::verilog::emit_with_names`
   (names from `emit_verilog::project_names` over the loaded files, so an
   extern's spelling equals `mimz compile`'s); a failure goes through
   `ir_pipeline::report`.
4. Extern check: a `BlackBox` cell with no Verilog file, or a listed file that
   does not exist -> `E1505`.
5. Pins: `build::pins::parse_pcf` (`E1506`: unreadable file or a bad line),
   then `pins::resolve(board, user, ports)` with `Emitted::ports` as
   `(IR name, Verilog name, width)`: the preset first, the user PCF over it;
   `Unpinned` -> `E1501`, `NotAPort` -> `E1502` (with a `bit_hint` for a vector
   port named whole or an index past its end), `Conflict` (two different pins
   for one port bit in the user PCF) -> `E1507`.
6. Toolchain: `build::toolchain::Toolchain::discover` (`MIMZ_OSS_CAD` > `[build]
toolchain` > PATH); a missing `yosys`/`nextpnr-ice40`/`icepack` -> `E1504`.
7. `build::flow::run` in the work folder (`--work`, else
   `<source dir>/build/<top>/`): writes `top.v` and `pins.pcf`, removes stale
   outputs and the old bitstream, then `yosys` (`yosys_script`: quoted paths,
   `synth_ice40 [-noabc] -top`, JSON + Verilog + `stat`), `nextpnr-ice40`
   (`--<device> --package --freq --log`), `icepack`. A tool's own log wins;
   otherwise its stdout/stderr are saved as `<tool>.log`. A failure is
   `FlowError::ToolFailed { tool, log, tail }` (last 15 lines).
8. Report: the bitstream path, the `-noabc` note on Windows, one
   post-route max-frequency line per clock (`max_freq_lines` keeps the last
   line per clock and drops nextpnr's `$...` suffix), the `SB_` cell counts,
   the work folder.

Names: Yosys's `-top`, the work folder and the default `<top>.bin` all use
`Emitted::top` (the legal ASCII Verilog name). Config: `[build]` in
`src/config.rs` (`BuildConfig`, `deny_unknown_fields`); relative `[build]
pcf`/`toolchain` and `[compile] verilog_files` resolve against the
`mimz.toml` directory, `--pcf`/`--extern-src`/`--work` against the cwd.
`mimz doctor` probes the three tools (Warn, never Fail).

Codes `E1501`-`E1507` are build-stage codes (docs/code/06), with
`mimz explain` entries; they are not checker codes. Tests: unit tests in
`src/build/{boards,pins,toolchain,flow}.rs`; tool-free CLI errors in
`tests/cli.rs` (`build_*`); with the suite, `tests/synth_flow.rs` (Yosys's
netlist simulated in Icarus with `ice40/cells_sim.v` against `ir::exec`, and
`mimz build` end to end), run in CI by the `synth` job on Linux.

## Operational commands (bin-only: `init` / `doctor` / `completions` / `check --watch` / `repl` / `eject`)

These are **not** lib modules - they live in `src/commands/` (bin-only) and touch
the OS, not the pipeline, so they stay out of the library (the WASM build and LSP
never need them). They are thin by design; documented here so the maintainer map
is complete (the friendly walkthrough is `docs/source-guide/09-tooling-and-entry.md`).

- **`mimz init <name>` (`commands/init.rs`).** Scaffolds `./<name>/`: a documented
  `mimz.toml` and a starter `<name>.mimz` (a free-running counter + a passing inline
  `test` block), so `mimz test`/`mimz compile` work on the new project immediately.
  `module_name` derives a valid identifier from the project name (PascalCase the
  alphanumeric runs, Tamil letters kept as-is, `Top` fallback). Refuses a non-empty
  target directory; a name containing a path separator is an error.
- **`mimz doctor` (alias `mimz env`, `commands/doctor.rs`).** Prints a toolchain &
  environment report and runs an in-memory pipeline smoke test (`compile_string` on a
  4-bit adder). The runtime is fully in-process (sim/test/eval never shell out), so
  `iverilog`/`verilator`/`gtkwave` are **optional** cross-check/waveform tools -
  missing ones are `Warn`, only a broken pipeline / unwritable temp dir / malformed
  `mimz.toml` is a `Fail` (non-zero exit). `--dev` adds the contributor toolchain
  (rustc, cargo, the `wasm32-unknown-unknown` target, wasm-pack, nextest, node).
- **`mimz completions <shell>` (`commands/completions.rs`).** Prints a shell
  tab-completion script (bash/zsh/fish/powershell/elvish) to stdout, generated from
  the live clap command tree (`crate::Cli::command()`), so it can never drift from
  the real subcommands/flags.
- **`mimz check --watch` (`commands/check.rs`, `watch` feature).** Re-runs `run_check`
  on every save. It watches the **directories** holding the entry file and every
  transitive import (not the files - so editor atomic-saves still fire), reacting only
  to `.mimz` changes, debouncing the per-save event burst (100 ms drain). The watch set
  is reconciled to the project after each run: new import dirs are added; dirs that
  dropped out of the project are unwatched - but only after a _successful_ load, so a
  parse error never loses the last good watch set and the fix-save is never missed
  (rationale: `docs/log/2026-06-25.md`). Gated behind the `watch` feature (on by
  default; the WASM build drops it, since `notify` pulls OS file-watch APIs that don't
  build on `wasm32`).
- **`mimz repl` (`commands/repl.rs`).** Interactive line-by-line expression and declaration
  evaluator powered by `rustyline` with history and syntax-aware parsing.
- **`mimz eject std` (`commands/eject.rs`).** Extracts all embedded standard library
  modules from `stdlib.rs` to disk in the local `./std/` directory.

## Scope discipline

Most of these grow incrementally: `explain` grows one code at a time,
`translate`/`pretty` cover keyword flavor and all five landed word-order flips
(clocked block, conditional, if-expression, match, test header), and `morph`
ships the selection + inflection mechanism with the native-authored catalog
(34 of 75 codes; C3 ratified 2026-06-15). `sim` is the exception - Phase 1.5 is
feature-complete (the combinational `comb`, the event-driven kernel, VCD/trace,
and `mimz test`). Each documents its own limits in its module header so the
honesty rule (spec/01) holds for the tooling too.
