# Changelog

All notable changes to **Min-Mozhi (மின்மொழி)**. The project has **two version
axes** (see [`spec/06-editions.md`](spec/06-editions.md)):

- **Compiler version** - the `mimz` binary / crate version (`Cargo.toml`).
- **Language edition** - a codename + year + serial (`wingless-butterfly-2026-1`).
  Surfaced by `mimz --version`, in every emitted Verilog header, and here.

Format follows [Keep a Changelog](https://keepachangelog.com).
Compiler versions follow [SemVer](https://semver.org).

---

## [Unreleased]

### Fixed

- A `fn` can return a bundle, and a bundle literal or `if` can be passed to a
  bundle parameter (BUG-10).
- May break: the fields of a bundle literal in a `fn` `let`, or under an `if` or
  `match` in its result, are now width-checked. A `let` literal matching no
  bundle of the `fn` is E0901, and re-binding a `let` to a bundle of another
  shape, or a parameter's name to one of its fields, is E0813.
- `??` with a literal or `if` operand no longer emits invalid Verilog.
- A `test` block can call any `fn`, in `mimz test` and the generated testbench
  (BUG-167).
- A child instance's bundle output can be passed to a `fn` (BUG-170).
- With several `test` blocks, the generated testbench runs all of them; the
  first to finish no longer hides a later failure (BUG-171).

---

## [0.4.1] - 2026-12-31 · Language edition: Wingless Butterfly `wingless-butterfly-2026-1`

Closes ways around the clock, loop and driver checks, and fixes many cases of
wrong or unbuildable output. Some designs that passed `mimz check` are now
refused.

### Changed

- May break: a second `reset` that no instance uses is an error (E0305), and so
  is a `=` drive at a runtime index (E0201).
- May break: designs that crossed clocks, looped or left bits undriven and
  still passed `mimz check` are now refused (BUG-152..157).
- May break: an array literal argument wider than, or signed differently from,
  the parameter's elements is refused (BUG-141).
- May break: inside an `if` or a loop, a `fn` `let` that re-binds an outer
  name with another signedness is refused (E0813).
- May break: a `let` whose width changes with the loop variable is refused
  (E0813, BUG-186).
- May break: a constant `let` that a branch or loop re-binds has a width and sign
  of its own, so mixing it with other widths or `signed` is refused (BUG-187).
  `let k = 5`, then `let k = 6` in an `if`, is `bits[3]`: returning it as
  `bits[8]` now needs `extend(k, 8)`.
- May break: a `loop`, `repeat` or `foreach` variable named like a signal is
  now width-checked as the variable, not the signal (BUG-202).
- May break: a `fn` `let` inside a loop may not share its name with both the
  loop variable and an outer binding (E0813).
- May break: a `sync loop` cannot start below zero, or have an empty range
  (E0201, BUG-209, 215).
- May break: in a `fn`, a `foreach` cannot loop over an array whose name a
  `let` or an outer element has taken (E0417, BUG-218).
- May break: a `let` in an `if` or a loop cannot turn an outer name into an
  array, a value or an array of another shape (E0813), and a `let` cannot copy
  a whole array (E0414, BUG-222).
- May break: a payload sized by a module `const` or parameter is now
  width-checked where it is built and bound (BUG-214).

### Fixed

- An imported `fn` reads the constants of its own file. It silently took the
  importer's constant or parameter of the same name (BUG-169).
- With several `test` blocks, the first to finish no longer hides a later
  failure in the generated testbench (BUG-171).
- A `fn` named like a signal or parameter no longer gives invalid Verilog
  (BUG-168).
- A `signed` `let` in a `fn` is no longer unsigned in the Verilog (BUG-173).
- `let` and `foreach` names reused at another width in a `fn` no longer share
  one `reg` (BUG-174).
- A `fn` can build, hold, take and return an enum value (BUG-172), and a
  `match` on a built value gives valid Verilog (BUG-175).
- Enum payloads, constant `let`s, imported type widths and array indexes in a
  `fn` no longer give wrong hardware (BUG-178..181).
- `mimz test` gives a `fn` result its declared width, and `encoding()` of a
  variant the enum's width (BUG-177, 182).
- Smaller `fn` faults (BUG-183..185).
- Re-bound constants, `let k = i`, tagged enums over 128 bits, and array and
  bundle arguments of a `fn` (BUG-187..190).
- A re-bound array that reads itself, loop variables in `mimz test`, and wide
  `fn` parameters (BUG-195, 196).
- `mimz test` treats a clocked `loop` variable as a constant (BUG-197), and
  runs loops that start below zero (BUG-205).
- A `fn` called from a loop, and a loop in an instantiated module, keep their
  own names in `mimz test` (BUG-206, 207).
- A `match` binding named like a constant gave wrong hardware (BUG-208).
- `check` no longer panics on huge loop bounds (BUG-210).
- A loop or `match` variable that reuses a name means the variable in every
  backend (BUG-204, 208, 212).
- Payloads sized by a module `const` are width-checked (BUG-214).
- `foreach` in a `fn` reads the array its name holds, with that array's length
  and sign (BUG-218, 221).
- A `let` in a `fn` cannot overwrite a `foreach` loop index (BUG-223).
- A computed value on an instance port keeps its width in the Verilog
  (BUG-219).
- The clock-crossing, combinational-loop and driver checks can no longer be
  bypassed through a bundle field, `const if`, `sync loop`, a synchronizer
  expression or non-default parameters (BUG-152..157).
- A module's registers no longer turn asynchronous because a second reset is,
  and `mimz test` clears an `async reset` without a clock edge (BUG-158, 159).
- Bundle and `?` registers, `let { }`, and bundle literals on instance ports
  build (BUG-160, 161, 163). A runtime index drive is refused (BUG-162).
- A reset is no longer reported as unused (BUG-164).
- A generated testbench compiles for a module with bundle ports (BUG-165).
- A test can name an enum variant, and a testbench gives an enum port its full
  width (BUG-166).
- A `signed` value bound by a `match` pattern keeps its sign (BUG-150).
- A `signed` `>>` in an `if` or `match` branch beside a literal gives the same
  result in the Verilog as in `mimz test` (BUG-151).
- `unsigned()`, `signed()` and bit selects work on a `match` binding (BUG-149).
- A module's enum with a payload sized by a parameter now has the right width in
  every instance, in the simulator and the Verilog (BUG-147).
- Two modules that each declare an enum of the same name compile (BUG-148).
- `encoding` used above the `enum` it names no longer crashes the compiler
  (BUG-146).
- A constant expression beside a `signed` value, such as `s * (1 << 2)`, no
  longer turns the Verilog operation unsigned (BUG-145).
- A `const` beside a parameter-sized signal is no longer cut to the signal's
  width in a narrower instance (BUG-143).
- Selecting from or truncating a `bit` compiles (BUG-144).
- `??` in a `test` block still does not work, but the error now says what to
  write instead (BUG-140).
- `check` rejects an array literal argument whose elements are wider than, or
  signed differently from, the parameter's element type. It used to truncate
  them silently (BUG-141).
- `mimz ir` and `mimz build` give the right value for a `signed` value shifted
  right and then left (BUG-142).
- `mimz eval` handles enum signals and variants (BUG-38).
- An enum constructor or variant behind `if`/`match` compiles inside a
  concatenation or `encoding()` (BUG-74), and a wrapping payload argument no
  longer gives invalid Verilog (BUG-103).
- Parameters in a slice bound or `extend`/`trunc` width inside a concatenation
  compile (BUG-109, BUG-122).
- A signal named like an enum constant no longer stops `mimz compile`; the
  constant is renamed (BUG-101).
- The emitted Verilog no longer cuts `5 + c` or `K * c` to the signal's width
  when the constant is wider (BUG-123), or treats `&a`, `|a`, `^a` and `!a` as
  wide as `a` (BUG-124). Both gave wrong values with no error.
- The simulator types constant `&`, `|`, `^`, `<<` and `>>` as `check` does
  (BUG-125).
- `mimz compile` accepts a constant shift or constant operand inside a
  concatenation, such as `{a >> K, b}` (BUG-126).
- `mimz ir` and `mimz build` accept a constant wider than the signal next to it
  (BUG-127).
- A module parameter next to a narrower signal, as in `P + c`, is no longer cut
  to the signal's width in the emitted Verilog, and `a << P` compiles (BUG-128).
- `mimz build` keeps the sign of a `signed` value shifted left (BUG-129).
- `mimz build` computes arithmetic on negative `const`s correctly (BUG-130).
- `mimz compile` no longer writes `--3` for `-M` when `M` is negative
  (BUG-131).
- A bit index on an expression, such as `(a + b)[1]`, compiles inside a
  concatenation (BUG-132).
- A runtime index past the end is defined: a bit read gives 0, a memory read its
  init value, a write does nothing. `sim` accepts a runtime bit index (BUG-133,
  BUG-135).
- The emitted Verilog keeps the width of a computed index (BUG-134, BUG-136).
- A memory write past the end no longer lands on another word after synthesis
  (BUG-137).
- `mimz build` warns about Yosys releases before 0.69, which synthesize narrow
  signed comparisons with a negative value wrongly (BUG-138).
- `mimz sim` no longer reads an `if`/`match` over constants of both signs as a
  negative number (BUG-139).

---

## [0.4.0] - 2026-12-27 · Language edition: Wingless Butterfly `wingless-butterfly-2026-1`

Fixes a case where `mimz compile` gave wrong hardware with no warning, and
keeps generated names clear of Verilog and SystemVerilog reserved words. Two
changes may break existing designs.

### Changed

- May break: a `reg` reset or `mem` initial value that reads a signal is now
  E0201. It never simulated, and the Verilog it produced had no fixed value
  (BUG-118).
- **May break existing code:** `mimz compile` adds a `_` to a name that
  SystemVerilog reserves, such as `logic`, `bit`, `byte` or `priority`. Such a
  port used to work in a Verilog-only tool; connect to it as `logic_` now. Pins
  of an `extern module` are unchanged.

### Fixed

- The emitted Verilog no longer treats `extend` of a named constant or
  parameter as 32 bits, which gave wrong values under `~` with no error
  (BUG-121).
- The simulator accepts any constant `reg` reset or `mem` initial value,
  including concatenations, `extend`, `fn` calls and enum payloads (BUG-119,
  BUG-39).
- `mimz compile` accepts `extend` or `trunc` of a named constant inside a
  concatenation (BUG-120).
- The simulator accepts a constant next to a `signed` value, as in `a + 5`,
  and no longer misplaces bits when a constant is used in `*` inside a
  concatenation (BUG-107).
- `mimz translate --order` no longer turns `(~a)[0]` into `~a[0]`, a different
  circuit, or `& &a` into `&&a` (BUG-117).
- `mimz translate --order` output no longer fails to parse on long operator
  chains (BUG-75).
- `mimz compile`: a name that is a Verilog keyword, such as `in small: bit`, no
  longer gives Verilog that does not compile. It is written as `small_`, so use
  that name when you connect to it from your own Verilog (BUG-116).

---

## [0.3.2] - 2026-12-25 · Language edition: Wingless Butterfly `wingless-butterfly-2026-1`

The same compiler as 0.3.1, released again so that it has downloads. 0.3.1
was published before its files were attached, and a published release cannot
take new files.

**Upgrading from 0.3.0 or earlier:** `mimz compile` could give Verilog that
differed from `mimz sim`, with no warning. Recompile after you upgrade.

### Fixed

- `match` on a computed value, such as `match (b +% 1)`, could miss an arm.
- A sign-extended value connected to a wider instance port lost its sign.
- A wrapping result kept its carry when its width came from a module parameter,
  such as `extend(b[K:0] +% 1, 8)`.
- A negation lost its extra bit inside a cast, shift, concatenation or `match`,
  such as `unsigned(-a)`.

### May break existing code

- A port, signal, module parameter or `fn` binding may no longer share the name
  of a file `const`. It is now error `E0005`; rename one of the two.

---

## [0.3.1] - 2026-12-25 · Language edition: Wingless Butterfly `wingless-butterfly-2026-1`

A patch release: `mimz compile` could give Verilog that differed from
`mimz sim`, with no warning.

### Changed

- A port, signal, parameter or `fn` binding may no longer share a file `const`'s
  name (`E0005`). `mimz compile` used the constant in its place (BUG-106).

### Fixed

- `mimz compile`: a `match` on a computed value such as `b +% 1` compares it at
  its own width instead of keeping the carry (BUG-111).
- `mimz compile`: a sign-extended value connected to a wider instance port keeps
  its sign (BUG-110).
- `mimz compile`: a wrapping result over a parameter-sized slice or `trunc`, such
  as `extend(b[K:0] +% 1, 8)`, no longer keeps the carry (BUG-112).
- `mimz compile`: a negation keeps its extra bit inside a cast, shift,
  concatenation or `match` (BUG-115).

### Added

- iCEBreaker pin files for the `demo/` ALU and CPU. Neither has run on a board.

---

## [0.3.0] - 2026-12-23 · Language edition: Wingless Butterfly `wingless-butterfly-2026-1`

The synthesis release: Min-Mozhi now has its own IR and can take a design to
an iCE40 bitstream. That flow is **beta**. It is validated in simulation and
by cross-checking the two netlist forms, and has **not yet run on a real
board** (GAP-24).

### Added

Synthesis (beta):

- **`mimz build`** - synthesize a design into a Lattice iCE40 bitstream:
  check -> IR -> optimizer -> netlist -> Yosys `synth_ice40` -> nextpnr-ice40
  -> icepack. `--board icebreaker` (iCEBreaker v1.0 pin preset), `--pcf`,
  `--freq`, `-o`, `--work`, `--extern-src`; `[build]` in `mimz.toml`
  (`board`, `pcf`, `toolchain`, `freq`, `netlist`). Needs the OSS CAD Suite
  (`MIMZ_OSS_CAD`, `[build] toolchain` or PATH; `docs/BUILD.md`). On Windows
  `synth_ice40` runs with `-noabc` (a Yosys bug on that platform). Guide
  chapter 11.
- The netlist handed to Yosys is **JSON** (`read_json`) by default;
  `--netlist verilog` goes through structural Verilog-2005 instead.
- **`mimz ir`** - print a module's IR (line or `--sexpr` form), optimized or
  `--no-opt`, with `--module`, `--param` and `--stats`; lowering failures are
  reported as an IR limitation or an internal compiler error.
- The Min-Mozhi IR (`spec/07-ir.md`) and its optimizer (constant folding, mux
  simplification, dead-cell elimination).
- A register powers on at its declared value in `mimz build`, as in
  `mimz compile`. A design that can write one memory twice on a clock edge is
  reported as unsupported.
- A memory read into a register synthesizes to iCE40 block RAM.
- `mimz doctor` reports the synthesis tools (`yosys`, `nextpnr-ice40`,
  `icepack`) as an optional section.

Language:

- **Wire type inference** - `wire x = a + b` takes its type from signals
  declared above it; `E1117` asks for the type where it cannot be inferred.
- **`pipeline(expr, stages = N, clock = c)`** - delays a value by N clock
  cycles (`E1118`). The keyword was already reserved, so no existing program
  breaks. Its Tanglish (`kuzhaai`) and Tamil (`குழாய்`) spellings are
  **provisional**, pending native review.

Diagnostics:

- `E0304` (an instance's omitted `clock`/`reset` has no same-named parent
  signal to connect to), `E1117`, `E1118`, `E1303` (an `extern module` alias
  that is not a Verilog identifier) and `E1501`-`E1507` for `mimz build`.

Tooling and CI:

- A `synth` CI job runs the synthesis tests on Linux with a pinned OSS CAD
  Suite.

### Changed

Programs that compiled before and are now rejected (each produced broken
hardware):

- An omitted `clock`/`reset` connection with no same-named parent signal is
  `E0304` (BUG-80).
- A constant read of an instance-array slot that does not exist is `E0415`
  (BUG-78), and so is an instance-array index that uses a parameter (BUG-94).

Building from source:

- The minimum Rust version is **1.93** (was 1.85).
- Dependencies upgraded, including ratatui 0.30, notify 9 and
  `vscode-languageclient` 12.

### Fixed

- BUG-77: `mimz sim` sized a constant `if`/`match` branch at its own width, so
  `~` over it disagreed with the emitted Verilog.
- BUG-78: the checker accepted an out-of-range instance-array index.
- BUG-79: `mimz sim` reset every register when any reset was high; each
  register now follows its own reset.
- BUG-80: an unconnected clock/reset passed `mimz check` and left a floating
  net in the Verilog.
- BUG-81, BUG-82: two flaky tests.
- BUG-83 to BUG-87 (found by the review before the release): `mimz build`
  produced wrong hardware for several `on` blocks on one edge, a narrow runtime
  bit index, a nested `if` inside a `match`, a memory write during reset, and
  two writes to one memory.
- BUG-88: registers in `mimz build` ignored their declared power-on value.
- BUG-89 to BUG-91: `mimz sim` read `0 - 1` as 3 in a `signed[4]`, dropped a
  reset-less child's memory writes during the parent's reset, and rejected a
  runtime bit index.
- BUG-92: a file-level enum produced Verilog that did not elaborate.
- BUG-93: wire inference sized `+`/`-` from the left operand.
- BUG-94: a parameter used as an instance-array index crashed `mimz ir`.
- BUG-95: constant subtraction as an operand crashed `mimz ir`.
- BUG-96: `E.None` in an enum with payloads was encoded wrongly by `mimz sim`
  and `mimz build`.
- BUG-97: `mimz compile` read negative constant arithmetic as unsigned.
- BUG-98: `mimz compile` inverted `~x` at the wider width, so `b + ~b` was
  wrong.
- BUG-99: `mimz compile` sized temporary wires from a parameter's default, so
  an instance that overrode it lost bits.
- BUG-102: an instance port sized by a defaulted parameter left the name
  unbound.
- BUG-108: a sign cast on a port connection crashed Yosys.
- BUG-104: `mimz sim` read a signal named like a file `const` as the constant.
- BUG-105: a bare literal made signed Verilog arithmetic unsigned.
- Known and open: BUG-100, BUG-101, BUG-103, BUG-106, BUG-107 and BUG-109 to
  BUG-113.

---

## [0.2.0] - 2026-08-29 · Language edition: Wingless Butterfly `wingless-butterfly-2026-1`

Keyword-set **version** stays `v1`, so this is not a new language edition -
but thirteen reserved words were **activated**, and nine of them break
v0.1.0 programs that used them as identifiers (see _Changed_).

### Added

Language surface:

- Combinational functions - `fn name(p: bits[8]) -> bits[16] { ... }`,
  lowered to Verilog `function automatic`; recursion banned (`E0805`),
  widths checked (`E0804`).
- Statement-based `fn` bodies - `let` / `if` / `return` inside a `fn` for
  guard-clause style (priority-selected result, not a silicon early-exit).
  New keyword `return`/`thirumbu`/`திரும்பு`; unreachable code after
  `return` is `E0812`.
- Tagged-union enums - variants carry payload fields, `match` patterns bind
  them, OR-arm binding intersection checked (`E0806`-`E0808`).
- `Enum.Variant(a, b)` construction - the write-side counterpart to
  tagged-union `match`; reuses `E0806`/`E0401`/`E0103`.
- Bundles - `bundle Name { field: type }`, parametric bundle types, bundle
  literals `{ ... }`, and `let` destructuring; flattened to prefixed
  scalars in emitter and simulator (`E0901`-`E0912`).
- Structural bundle matching (2.9) - bundles match by required-field shape,
  not declared name, across lets/drives/instantiation ports/fn signatures
  (`E0910`; also fixes non-flattened Verilog for bundle ports across
  instantiations).
- Valid-bundle sugar - `bit?` / `bits[N]?` / `signed[N]?` desugar to a
  synthesized `{ valid, data }` bundle; `??` unwraps (`T? ?? T`) or OR-muxes
  (`T? ?? T?`), always an ordinary mux, never tri-state (`E0911`/`E0912`).
- Array-typed `fn` parameters and array literals `[e1, ..., eN]` -
  elaborate to N scalars; constant indices fold, runtime indices become a
  priority mux (`E0411`-`E0417`).
- `foreach <var> in <source>` - range form and array/mem-element form;
  desugars to existing `repeat`/`loop` machinery before checking/emitting
  (`E0417`). Tanglish/Tamil spellings provisional.
- Control-flow additions:
  - `loop` in `on` blocks and `fn` bodies - unrolled, sharing `repeat`'s
    unroll budget.
  - `sync loop` - clock-domain counter loop lowered onto the reg/process
    machinery.
  - `const if (cond) { ... }` - compile-time module-item conditional
    (`E0811`).
  - `default name <- expr` assignment (`E0809`/`E0810`).
- Verilog FFI - `extern module Name(...) { ... }` declares the port shape
  of real hand-written/vendor Verilog; scalar ports only (`E1301`/`E1302`);
  simulator taints extern outputs unknown (`extern_sim = warn|strict` in
  `mimz.toml`); companion `.v` files join via `[compile] verilog_files`
  and `--extern-src`.
- CDC primitives - `sync.double_flop(...)` / `sync.pulse(...)` for
  clock-domain crossings, 1-bit only with a metastability guard
  (`E0702`-`E0705`, parser `E1116`); spec section 1.2b.
- New builtins - `clog2(n)` (`E0420`: cannot size a port - Verilog-2005
  port lists cannot call constant functions), `encoding(e)` enum-to-bits
  cast, `assert(cond [, "msg"])` hard runtime invariants,
  `cover(cond [, "label"])` coverage hit counters.
- Wide constants - compile-time values are arbitrary-width; decimal
  literals and const-folding work past 128 bits, wide `match`
  exhaustiveness no longer overflows.

Tooling:

- `mimz test --emulate` - `sim` blocks bind ports to virtual peripherals
  (`led`, `uart_tx`, `uart_rx`, `speaker`) with real-time pacing, a
  terminal dashboard, UART TCP sockets, and host audio (`cpal`). Opt-in;
  auto-degrades outside a TTY.
- New CLI commands - `init`, `doctor`, `completions`, `eject std`,
  `check --watch`; restructured colorized help.
- Embedded standard library - `std.*` imports with trilingual routing;
  `mimz eject std` vendors the sources; first modules shipped (debouncer).
- LSP upgrades - hover, go-to-definition, completion (was diagnostics-only
  in v0.1.0).
- Packages/namespacing - qualified references (`Module.item`), per-file
  uniqueness, import resolution with ambiguity diagnostics
  (`E0110`/`E0111`).
- Parser error recovery - placeholder nodes give multi-error reporting
  instead of fail-on-first.

### Changed

- **BREAKING:** `<<` is now lossless like `+`/`-`/`*`: `bits[W] << k` is
  `bits[W+k]`; a runtime shift amount grows by its own worst case
  (`2^N - 1` for a `bits[N]` amount). Previously `<<` silently kept its
  left operand's width and could drop bits real Verilog's own `<<`
  produces (BUG-30/BUG-11). `>>` is unchanged. Re-shifting idioms need an
  explicit `trunc`; `E0401` explains the growth rule at the point of
  failure.
- **BREAKING:** thirteen words became active keywords: `fn`, `sync`,
  `default`, `extern` (previously reserved - safe), plus `bundle`, `loop`,
  `foreach`, `return`, `assert`, `cover`, `sim`, `bind`, `speed` (not
  previously reserved). A v0.1.0 program using any of the latter nine as
  an identifier now fails with `E1101` and must be renamed; `mimz
translate` has no auto-migration for this yet.

### Performance

- `mimz compile` register bookkeeping behind an `Rc` - ~27x faster at
  4000 registers (GAP-12).
- Simulator skips timeline capture unless `--trace` is requested.

### Security

- `[lib] std` override in `mimz.toml` is sandboxed to the workspace root
  (SEC-7).

### Fixed

Eight rounds of adversarial review of the Verilog backend (`docs/audit/`,
one `review-*.md` per round). Ledger at this release: **75 bugs filed,
68 fixed, 5 open**, plus two special cases - BUG-10 is half-fixed (see
Known issues) and BUG-12 was re-filed under a later number.

- **Width-rule family (34 instances, BUG-28 .. BUG-68)** - checker, emitter,
  and simulator each implemented some width rules separately and
  disagreed; round 8 was the first round to add no new instance.
- **Self-determined-position hoist (BUG-63 .. BUG-72)** - concat members,
  reduction operands, `$signed`/`encoding` arguments and six other
  positions now get an explicitly-widened temporary, including symbolic
  (parameter) widths.
- **Declaration order (BUG-70)** - instance outputs could be referenced
  before their wire declaration (accepted by `mimz check`, rejected by
  every real elaborator); now declared in a separate pass.
- **Testbench const scope (BUG-71)** - `--emit-testbench` could take the
  wrong `const if` branch and report the opposite verdict to `mimz test`;
  the last silent divergence in the series.
- **Sibling same-named local enums (BUG-76, post-gate)** - two different
  modules in one file each declaring their own `enum State { .. }` (an
  ordinary FSM pattern) panicked the emitter; it now resolves a module's
  own local enums before the project-wide table, matching the checker's
  existing scoping rule.

Guarding the same ground going forward:

- Runtime declaration-order invariant over every emitted identifier.
- Full `iverilog -g2005` elaboration of all 226 corpus files on CI.
- 90 emitted testbench modules asserted PASS under real `vvp`.
- 5000-seed differential fuzz against Icarus (`tools/gate.sh`).

### Known issues

Ledger totals: eight open gaps (`docs/audit/gaps.md`), five open bugs
(`docs/audit/bugs.md`). The ones most likely to be met:

- **GAP-1** (HIGH, architectural) - no IR; width/kind semantics implemented
  three times over. Root cause of the width-rule family, and the v0.3
  direction. The claim "Verilog matches its own type system" is **not** made.
- **GAP-20** (HIGH, testing) - fuzz generator leaves `reg` resets / `mem`
  initialisers outside the generated grammar; needs an Icarus-only oracle.
- **GAP-8** (MEDIUM, language) - no division operator, attributes, or
  pipelines.
- **GAP-2** (MEDIUM, simulator) - simulator is 2-state; no per-bit X
  propagation. Use `vvp` on the emitted testbench when that matters.
- **BUG-10** (MEDIUM, half-fixed) - bundle-typed `fn` params flatten
  correctly, returns get a diagnostic, but the real returns-side flattening
  is still pending; avoid bundle-typed `fn` returns until closed.
- **BUG-32** (MEDIUM) - `mem` lowers to an `initial` block: FPGA-only, not
  ASIC-synthesizable, unresettable.
- **BUG-38** (MEDIUM) - simulator rejects enum-typed signals, ports, wires.
- **BUG-39** (MEDIUM) - a `reg`'s reset value cannot be a payload-carrying
  `EnumConstruct`.
- **BUG-74** (MEDIUM) - an `if`/`match`-wrapped `EnumConstruct` passed
  directly to `encoding()` is refused; bind it to a named `wire` first.
- **BUG-75** (LOW) - pretty-printer adds one parenthesization recursion
  level the parser's depth limit doesn't expect; an expression parsed at
  the exact ceiling may fail to re-parse after `mimz fmt`.

### Test suite

- **1321 passing tests** across unit (lexer, parser, checker, emitter,
  morph, sim, translate, grammar-sync, hardware-emulation) and integration
  (examples, golden files, Icarus differential, fuzz corpus,
  self-determined regression, external modules, packages, lab lessons,
  docs staleness guard).
- **Golden-file pinning** - example Verilog byte-pinned in `tests/golden/`
  (87 `.v` goldens: 70 module + 17 testbench).
- **`tests/fixtures/errors/`** - 121 `.mimz` files that must produce a
  specific E-code; a checker code without a fixture fails CI.
- **`grammar_sync`** - `lang/keywords.toml`, `spec/03`, and the TextMate
  grammar asserted mutually consistent.
- **`docs_sync`** - the test count in `docs/code/10-test-map.md`, the
  README badge, and `ROADMAP.md` must match the live suite.

### CI / Infrastructure

- **`release.yml` musl build fix** - the `x86_64-unknown-linux-musl`
  release target failed: `hw-emulation` (default feature) pulls `cpal`,
  which needs `pkg-config`/ALSA dev headers that don't cross-compile for
  musl. That target now builds `--no-default-features --features
lsp,bench,watch` instead. **Consequence: the released Linux (musl)
  binary ships without `mimz test --emulate`** (dashboard + `speaker`
  audio) - `--emulate` still parses but errors at runtime ("hardware
  emulation is disabled in this build"). Windows (MSVC) and macOS
  (Intel + Apple Silicon) release binaries are unaffected and keep every
  default feature. `mimz-sim` gained a headless `NullHost` (its own
  `EmulationHost` trait's null implementor) so the shell crate compiles
  cleanly either way.

---

## [0.1.0] - 2026-06-24 · Language edition: Wingless Butterfly `wingless-butterfly-2026-1`

The first public release. Phases 0, 1, 1.8, and 1.5 complete.
Keyword set v1 frozen 2026-06-15. 432 passing tests.

### Language - Core

#### Types and signals

- `wire` - combinational signal driven by `=` assignments; inferred-latch guard
  (unwired `wire` is a compile-time error `E0201`).
- `reg` - clocked state element driven by `<-` inside `on rise`/`on fall` blocks;
  mandatory reset value (no reset = `E0301`).
- `bits[N]` - unsigned integer of exactly `N` bits.
- `signed[N]` - two's-complement signed integer of exactly `N` bits; emitted as
  Verilog `wire signed` / `reg signed`.
- `int` - constant / parameter integer (not a signal type).
- `bool` - single-bit boolean (`true`/`false`).
- `clock` - dedicated clock-port type; drives `on rise`/`on fall` only.
- `reset` - dedicated synchronous-reset type; active-high, one reset per module.
- `async reset` - asynchronous reset variant; widens the always-block to
  `@(posedge clk or posedge rst)`; active-high only.
- `in`, `out`, `inout` - port directions.
- `mem m: bits[W][DEPTH] = init` - addressable register array; combinational
  indexed read, clocked indexed write, power-on initialiser.

#### Operators and arithmetic

- Lossless arithmetic: `+` / `-` / `*` grow width to hold the result; no silent
  truncation (`E0401`).
- Wrapping family: `+%` / `-%` / `*%` - explicit saturating/wrapping ops for
  when truncation is intended (emitted as Verilog `+`/`-`/`*` with the correct
  width).
- Bitwise: `&`, `|`, `^`, `~`.
- Shift: `<<`, `>>` (logical; `>>>` arithmetic).
- Comparison: `==`, `!=`, `<`, `<=`, `>`, `>=` (always returns `bool`).
- Concatenation: `{a, b, c}`.
- Replication: `{N{x}}` - the inner group repeated `N` times (Verilog `{N{x}}`).
- Bit-select: `x[i]`; slice: `x[hi:lo]`.
- Signed/unsigned guard: mixing `bits` and `signed` without an explicit cast is
  `E0402`.

#### Control flow

- `if <cond> { … } else { … }` - expression-oriented; mandatory `else` when
  driving a wire (`E0501`).
- `match <expr> { pattern => expr, … }` - exhaustive by default (`E0502`);
  don't-care patterns `0b1??` (binary only, this edition) map to Verilog `casez`.
- `on rise(clk) { … }` - rising-edge clocked block.
- `on fall(clk) { … }` - falling-edge clocked block (negedge sibling).

#### Modules and instantiation

- `module Name(PARAM: type = default) { … }` - parameterised module.
- Port and wire declarations inside the module body.
- Module instantiation with named ports.
- Cross-file instantiation via `load` (no C-style preprocessor).

#### Constants and parameters

- `const NAME: type = value` - compile-time constant.
- Module parameters resolved at instantiation.

#### Testing

- `test "name" { tick { … } expect { … } }` - inline test blocks compiled by
  `mimz test`; `tick` sets inputs, `expect` asserts outputs.

---

### Language - Safety Rules (compile-time, stable E-codes)

Every rule produces a teaching diagnostic with a `help:` line.

| E-code range    | Rule                                                            |
| --------------- | --------------------------------------------------------------- |
| `E0101`–`E0199` | Loader errors (file not found, encoding)                        |
| `E0201`–`E0299` | Wire/signal errors: undriven wire, multiple drivers             |
| `E0301`–`E0399` | Register errors: missing reset value, wrong assignment operator |
| `E0401`–`E0499` | Type and width errors: lossless overflow, signed/unsigned mix   |
| `E0501`–`E0599` | Control-flow errors: missing `else`, non-exhaustive `match`     |
| `E0601`–`E0699` | Scope and reference errors: undefined identifier, port mismatch |
| `E0701`–`E0799` | Clock/reset errors: multiple clocks, wrong domain crossing      |
| `E1001`–`E1099` | Lexer errors: illegal character, malformed literal              |
| `E1101`–`E1199` | Parser errors: unexpected token, unclosed brace                 |

All codes are stable and will never be renumbered or reused.

---

### Trilingual keyword system

- **Three keyword skins over one grammar**: English, Tanglish, Tamil - freely
  mixable within a single file; identical semantics.
- **Keyword set v1 frozen 2026-06-15** - English column immutable from this
  point; Tanglish/Tamil columns ratified after native-speaker panel review (C3).
- `mimz translate --flavor <english|tanglish|tamil|mixed>` - lossless,
  round-trip keyword conversion; preserves identifiers and formatting.
- `mimz translate --order <code|thamizh>` - converts between SVO (code-order)
  and SOV (Tamil natural word order).
- Native Tamil/Tanglish error messages - `lang/messages.toml`; 33 of 36
  diagnostic codes have native-authored translations; structured-arg
  interpolation (signal names inflected with Tamil case suffixes via
  `lang/case_suffixes.toml`).

---

### Grammar Engine (Phase 1.8) - `thamizh-order`

Natural Tamil SOV word order - the postpositional clause forms that make Min-Mozhi
code read like Tamil, not transliterated English:

- `<cond> enil { }` - if-expression flip (condition-first → `enil`).
- `yetram(clk) pothu { }` - clocked-block flip.
- `<expr> thernthedu { }` - match-expression flip.
- File-level `syntax thamizh` directive - activates the SOV parser profile;
  produces the identical AST as code-order.
- Milestone: the traffic-light FSM in pure Tamil script, natural word order,
  compiling to byte-identical Verilog as its English twin.

---

### Compiler pipeline

| Stage               | What it does                                                                                                                                        |
| ------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Lexer**           | Tokenises all three keyword flavors; Unicode identifiers (Tamil script native); `E10xx` errors                                                      |
| **Parser**          | Recursive-descent; full grammar; SVO and SOV profiles; `E11xx` errors; statement-level error recovery (`sync_to_newline`) for multi-error reporting |
| **AST**             | Typed nodes for all language constructs; source-span attached to every node                                                                         |
| **Checker**         | Six passes; all spec safety rules; `E02xx`–`E07xx`; every diagnostic carries a `help:` teaching line                                                |
| **Verilog emitter** | Synthesizable Verilog-2005; `repeat` unrolling; Tamil→ASCII transliteration; `wire signed` / `reg signed`; golden-file output pinning               |

---

### CLI commands

| Command                          | What it does                                                                       |
| -------------------------------- | ---------------------------------------------------------------------------------- |
| `mimz check <file>`              | Lex + parse + all checker passes; prints diagnostics                               |
| `mimz check --json <file>`       | Machine-readable JSON diagnostics (LSP / CI use)                                   |
| `mimz compile <file> -o <out.v>` | Full pipeline → Verilog; `--emit-testbench` adds a self-checking `_tb.v`           |
| `mimz sim <file>`                | Event-driven simulation; `--cycles N`, `--in`, `--sweep`, `--trace`, `-o file.vcd` |
| `mimz test <file>`               | Runs all `test { tick/expect }` blocks; pass/fail per test                         |
| `mimz translate <file>`          | Keyword-flavor and word-order conversion; `--flavor`, `--order`                    |
| `mimz fmt <file>`                | Format a `.mimz` source file                                                       |
| `mimz eval <expr>`               | Evaluate a constant expression                                                     |
| `mimz lsp`                       | Start the LSP server (used by the VS Code extension)                               |
| `mimz --version`                 | Prints compiler version + language edition (three lines: codename banner first)    |

---

### Simulator (Phase 1.5)

- In-house event-driven cycle simulator written in Rust - no external tool at
  runtime.
- Supports clocked and combinational designs.
- `--in key=value` - set input signals; `--sweep` - enumerate all input
  combinations.
- `--trace` - print signal values every cycle.
- `-o file.vcd` - deterministic VCD waveform output (viewable in GTKWave).
- `mimz test` - runs `tick`/`expect` test blocks; exit 0 = all pass.
- **Icarus differential**: `our_simulator_matches_icarus_bit_for_bit` -
  every example's simulation output is byte-compared against Icarus Verilog in
  CI; the simulator is an Icarus-equivalent, not an approximation.

---

### Tooling and editor support

- **VS Code extension** (`editors/vscode/`) - syntax highlighting for `.mimz`;
  live diagnostics via `mimz lsp`.
- **LSP server** - `mimz lsp`; diagnostics-only for v0.1.0; hover/completion
  gated on Phase 4.
- **`mimz-bench`** - internal benchmark binary; measures speed, accuracy, safety
  coverage, and memory usage; outputs an HTML report (`bench-report.html`).
- **WASM wrapper** (`crates/mimz-wasm`) - `compile_string(source, imports)`
  binding for the browser playground (Phase 4 web presence); built separately
  (`cargo build -p mimz-wasm --target wasm32-unknown-unknown`).
- **Fuzz targets** (`fuzz/`) - four libFuzzer targets: lexer, parser, checker,
  translate round-trip; `translate_roundtrip` fuzz crash fixed (masked-int `?`
  byte glueing onto romanized identifiers).

---

### Examples and demos

- **23 example designs × 5 keyword folders**: `english/`, `tanglish/`, `tamil/`,
  `mixed/`, `tamil-pure/`.
- All four core-flavor folders produce **byte-identical Verilog** from every
  example (CI-asserted by `tests/examples.rs`).
- Every example validated by Icarus Verilog (lint + self-checking testbench).
- **`demo/`** - accumulator CPU showcase: `mimz check` → `mimz test` →
  `mimz sim` → VCD waveform; the canonical end-to-end demo.
- Designs shipped: adder, counter, ALU, traffic-light FSM, shift register,
  barrel shifter, comparator, mux, priority encoder, full adder, half adder,
  D flip-flop, JK flip-flop, SR latch, 7-segment decoder, PWM generator,
  memory controller, accumulator CPU, and more.

---

### Test suite

- **432 passing tests** across unit (lexer, parser, checker, emitter, morph,
  sim, translate, grammar-sync) and integration (examples, golden files, Icarus
  differential, fuzz corpus).
- **Golden-file pinning** - every example's Verilog output is byte-pinned in
  `tests/golden/`; any emitter regression is caught immediately.
- **`tests/fixtures/errors/`** - corpus of `.mimz` files that must produce a
  specific E-code; adding a checker code without a fixture fails CI.
- **`grammar_sync`** - asserts that `lang/keywords.toml`, `spec/03`, and the
  TextMate grammar are mutually consistent; no stale keyword spellings.
- **`docs_sync`** - asserts the test count in `docs/code/10-test-map.md` matches
  the actual suite.

---

### CI / Infrastructure

- **`ci.yml`** - `cargo fmt`, `cargo clippy -D warnings`, `cargo test`,
  `cargo audit` (supply-chain), `RUSTDOCFLAGS="-D warnings" cargo doc`,
  `prettier`, `markdownlint`; Icarus Verilog differential (`REQUIRE_IVERILOG=1`).
- **`release.yml`** - cross-platform native builds: Linux (musl static),
  Windows (MSVC), macOS Intel + Apple Silicon; SHA256SUMS; automated GitHub
  Release from `RELEASE_NOTES.md`.
- **`deploy-site.yml`** - Astro documentation site build + Vercel deploy.
- **`dependabot.yml`** - weekly Cargo + GitHub Actions dependency updates.
- All third-party Actions SHA-pinned; `contents: write` scoped to the release
  job only.
- Binaries are **unsigned** for v0.1.0 (code signing deferred); `UNSIGNED.txt`
  in each archive explains the one-time macOS/Windows allow step.

---

### Reserved keywords (growth doctrine - R11)

Keywords reserved pre-v0.1.0 so no valid v0.1.0 program can claim them:

`fn`, `function`, `interface`, `bundle`, `channel`, `prove`, `extern`, `fixed`,
`requires`, `ensures`, `secret`, `system_fault`, `unsafe`, `where`, `type`,
`impl`, `trait`, `use`, `pub`, `mod`, `struct`, `enum`.

---

### Notable fixes (pre-release)

- **Shift truncation** (`crates/mimz-sim/src/sim/value.rs`) - `Shl`/`Shr` now guard
  `if r >= 128 { 0 }` before the `as u32` cast; no silent wraparound.
- **Testbench panic** (`mimz compile --emit-testbench`) - stem-less `--output`
  path (e.g. `..`) now produces a clean error instead of a panic.
- **Partial output on testbench error** - testbench is generated before either
  file is written; a testbench error leaves no stray `.v`.
- **Fuzz crash** (`translate_roundtrip`) - `is_word_byte` now includes `?` so
  masked-int tokens (`0b1?`) don't glue onto romanized identifiers after
  round-trip.
- **`--emit-testbench` with no test blocks** - now prints a `note:` and writes
  only the `.v` instead of silently doing nothing.

---

_Built 2026-06-24 · © 2026 Naveen R · MIT + Apache-2.0_
