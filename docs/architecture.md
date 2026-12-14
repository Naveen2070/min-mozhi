# Min-Mozhi - Architecture

> Living document (RULES.md R3: update whenever components or data flow change).
> Status: **Phases 1, 1.8, and 1.5 complete** - lexer, parser (code-order +
> thamizh-order), full checker (nine passes), Verilog emitter (repeat unrolling,
> transliteration, signed), CLI
> (`check`/`compile`/`lsp`/`explain`/`translate`/`eval`/`sim`/`test`/`fmt`,
> `--json`), LSP v0, all Icarus-validated. The **own simulator** is built and shipped
> (`mimz sim` clocked + combinational, deterministic VCD; `mimz test`
> tick/expect; three-layer Icarus differential). The **formatter** is shipped
> (`mimz fmt` - keyword normalization, strict-mode mix detection). The **IR**
> is shipped (`mimz_core::ir` - typed netlist, AST→IR lowering, two text
> formats, validation pass, executor); the optimizer and Yosys/nextpnr
> synthesis path remain planned.
> Last updated: 2026-09-04 (Phase 2 IR complete: `mimz_core::ir` module -
> data model, `Design` → `Module` lowering, line-based + s-expr text
> formats, 5-check validation pass, IR executor, golden snapshots,
> IR-vs-kernel differential fuzz leg, validation-rejection fixture corpus;
> see docs/plan/phase-2-ir-synthesis.md "IR" section for the shipped-item
> breakdown). Prior: 2026-09-01 (Phase 2 Step 0: promoted `elaborate`/`value`/
> `comb`/S0xxx runtime-diag catalog from `mimz-sim` to `mimz-core`, 3-crate
> boundary redrawn along the pure/impure split). Prior: 2026-08-22
> (doc-code audit: 77 checker error codes
> (E0001–E0912/E0420, E1301–E1302); 35 test suites / 1318 passing tests;
> error fixtures 120, goldens 88 `.v` (71 module + 17 `_tb.v`) + 1 `.vcd`,
> 200 top-level example files across 5 folders (44 english, 44 tanglish,
> 44 tamil, 43 mixed, 25 tamil-pure; +24 std/lib twins = 224 recursive);
> 3-crate workspace architecture). Prior: 2026-08-21
> (full docs audit: checker seven→nine passes
> (`extern_module.rs` E1301/E1302 pass added), E-code range E0001–E0909 →
> E0001–E0912/E1301–E1302 (73 codes total); `checker/tests.rs`/
> `parser/tests.rs` → per-topic `tests/` directories (11 and 13 files);
> tests/ 20→23 files, error fixtures 106→117, goldens 68→70 `.v` + 14→17
> `_tb.v`, example count corrected 187→175 (39 english/tanglish/tamil each,
> 38 mixed, 20 tamil-pure - top-level showcase files, excluding
> `std`/`lib` support `.mimz`); `lib.rs` pub mod 18→19). Prior: 2026-07-14
> (`foreach` doc-sync pass: example count 178→187,
> added `packages.rs`/`showcase.rs` to the test-file tree). Prior:
> 2026-07-10 (workspace-split: the compiler is now a 3-crate
> Cargo workspace - `mimz-core` (pure pipeline), `mimz-sim` (simulator +
> runner), `mimz` (root shell crate: fs I/O, the new `emulate` hardware
> peripherals, CLI facade); section 3 and Repository layout rewritten). Prior:
> 2026-07-06 (comprehensive doc audit - error codes E0001–E0909, example count 178, error fixtures 102, golden .v 68, lib.rs pub mod 18, accurate per-flavor breakdowns)
> spec version numbers, fixture counts, file counts across guide/code/source-guide)

---

## 1. The Pipeline

```
 source (.mimz)  ── any keyword flavor, code-order or thamizh-order
        │
        ▼
 ┌──────────────┐   one trilingual keyword table (lang/keywords.toml)
 │    LEXER     │   Unicode NFC idents · spans on every token
 └──────┬───────┘   records flavor used → error language, fmt
        ▼
 ┌──────────────┐   recursive descent · profile: code-order (P1)
 │    PARSER    │   + thamizh-order (P1.8) - same productions, flipped
 └──────┬───────┘   clause heads, one-token lookahead
        ▼
 ┌──────────────┐   ONE SHARED AST - everything downstream is
 │     AST      │   flavor- and word-order-blind
 └──────┬───────┘
        ▼
 ┌──────────────┐   name resolution · const folding · width rules
   │   CHECKER    │   single-driver · DAG · exhaustiveness · =/<- ·
   └──────┬───────┘   clock-domain typing · function checking E0801–E0812   (spec/02 section 6)
        ▼
 ┌─────────────────────────────────────────────────┐
 │                  BACKENDS                       │
 │  Phase 1    AST → Verilog emitter (.v)          │
 │  Phase 1.5  AST → elaborated graph → simulator  │
 │             (event kernel, two-phase commit,    │
 │              VCD writer, test runner)           │
 │  Phase 2    AST → IR → optimizer → Yosys/nextpnr│
 │             (IR + optimizer ✅ shipped, mimz ir; │
 │              v1 phase 1 ✅ mimz build: IR →     │
 │              Verilog → Yosys/nextpnr/icepack)   │
 │  Phase 3    IR → techmap → place → route →      │
 │             iCE40 bitstream (native)            │
 └─────────────────────────────────────────────────┘

 side tools (share lexer/parser/AST + pretty-printer):
   mimz translate  - flavor reskin ✅ 2026-06-13 (--to; lossless, token-level);
                     word-order (--order thamizh) ✅ Phase 1.8;
                     --romanize-names + reversible name-map sidecar ✅ 2026-06-15
   mimz explain    - long-form text per E-code ✅ 2026-06-13 (lib `explain`)
   mimz eval       - combinational evaluator ✅ 2026-06-13 (lib `sim::comb`;
                     a slice of the Phase 1.5 simulator - no clocks/regs)
   mimz sim        - full simulator ✅ Phase 1.5 (lib `crates/mimz-sim/src/sim/`; clocked +
                     combinational, --in/--sweep, --cycles, --trace, -o .vcd)
   mimz test       - tick/expect test runner ✅ Phase 1.5 (lib `sim::harness`)
    mimz fmt        - keyword normalization + strict-mode ✅ 2026-06-15
    mimz lsp        - language server ✅ v0 SHIPPED 2026-06-12 (diagnostics);
                     hover/go-to-def/completion ✅ SHIPPED 2026-06-25
```

## 2. Components

Built ✅ as of 2026-06-12 (Phase 1 complete):

- keyword table, lexer, parser (code-order), AST;
- checker - ALL spec/02 section 6 safety rules (names/consts/E-codes,
  width/type E04xx, driver/cycle E05xx, instantiation completeness E0302,
  match exhaustiveness E06xx, clock domains E0701) + combinational functions
  E0801–E0808 (symbol registration, arity, return width, recursion,
  payload-bindings, OR-arm intersection);
- Verilog emitter (repeat unrolling, Tamil→ASCII transliteration,
  `wire signed`; validated by Icarus differential tests and golden files);
- CLI (`check`, `compile`, `lsp`, `--json`);
- the diagnostics-only LSP v0 with its VS Code client.

Also built (Phase 1.8 + 1.5): the thamizh-order parser profile, and the own
simulator (`crates/mimz-sim/src/sim/`, `mimz sim`/`mimz test`).

The IR is built (`mimz_core::ir`), and so is its first optimizer pipeline:
`ir::opt::optimize` runs constant folding, mux simplification and dead-cell
elimination to a fixpoint. `mimz ir` (`src/commands/ir.rs`, pipeline in
`src/commands/ir_pipeline.rs`) is the CLI caller: `lower` -> `validate` -> `optimize` -> `validate` -> print, with
`ir::failure` turning a lowering/optimizer panic into a classified report.
Synthesis v1 emits from the IR in two phases (Decision 2026-10-02). Phase 1
is built (2026-10-04): `mimz build` (`src/commands/build.rs`, `src/build/`)
runs the same pipeline as `mimz ir`, emits the optimized IR as structural
Verilog-2005 (`mimz_core::backend::verilog`), pins the top-level ports (board
preset + PCF), and runs Yosys `synth_ice40` -> nextpnr-ice40 -> icepack into
an iCE40 bitstream. Phase 2 is built (2026-12-12): `mimz_core::backend::json`
emits the same IR as a Yosys JSON netlist, read with `read_json`; it is the
default netlist of `mimz build` (2026-12-12), and `--netlist verilog` (or
`[build] netlist = "verilog"`) keeps the structural Verilog route. The native backend remains planned.

| Component           | Phase   | Key design points                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| ------------------- | ------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **CLI** (`mimz`)    | 1 / 1.5 | `clap`; subcommands: `check`, `compile`, `fmt`, `translate`, `eval`, `explain`, `lsp`, `sim`, `test`, `init`, `doctor`, `completions`, `lint`, `repl`, `eject`, `ir`, `build` (handlers in `src/commands/`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| **Keyword table**   | 1       | `lang/keywords.toml` = source of truth; three columns per token, disjoint; loaded into one static map. Word changes are data changes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| **Lexer**           | 1       | Exact-match keywords after NFC normalization; Unicode identifiers; newline-terminator with continuation rules; full span tracking                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| **Parser**          | 1 / 1.8 | Handwritten recursive descent; syntax profiles share all expression/declaration code, differ only in clause-head order; `syntax thamizh` directive selects profile                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| **AST**             | 1       | Rust enums + exhaustive match; spans everywhere; the single contract between front and back ends                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| **Checker**         | 1       | ✅ ALL spec/02 section 6 safety rules; nine passes (symbols/extern-module ports/funcs cycle detection/funcs unreachable/consteval/names/widths/drivers/clocks), each with its own tests; stable E-codes E0001–E0912, E1301–E1303 (78 total)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| **Diagnostics**     | 1 / 1.8 | ✅ stable codes on EVERY stage (lexer E10xx, parser E11xx, loader E12xx) + `--json` wire format; Phase 1.8 adds the per-language catalogs + morphology helper; `mimz-core::diag` now owns BOTH the E-code checker catalog (`ALL_CHECKER_CODES`) and the S0xxx simulator runtime catalog (`ALL_SIM_CODES`, `bridge_code`, `diag_from_bridged`) since Phase 2 Step 0                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| **Verilog emitter** | 1       | Dumb, readable Verilog-2005; sync active-high reset from reg reset values; no optimization here                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| **Simulator**       | 1.5     | ✅ Elaborate → flat graph; event-driven kernel with two-phase commit (compute `<-`, then commit); 2-state by design; deterministic VCD out; `elaborate`/`value`/`comb`/S0xxx-diag now live in `mimz-core` (Phase 2 Step 0); `crates/mimz-sim/src/sim/` owns the kernel itself (kernel, harness, run, vcd, trace, host, wide) and consumes those from `mimz-core` via a thin re-export (`sim/mod.rs`, `sim/diag.rs`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| **IR**              | 2       | ✅ Contract: `spec/07-ir.md`. Typed netlist (`mimz_core::ir`): bit-addressable `NetId`/`Bits`, 33 `CellKind`s (arithmetic/logic/compare/mux/concat/slice/`Dff`/`Adff`/`Mem`/`BlackBox`/`Const`); `Design` → `Module` lowering (registers → `Dff`, memories → `Mem`, `fn` calls inlined, `extern module` → `BlackBox`); line-based + s-expr (dump-only) text formats; 6-check validation pass (drivers/widths/matched operands/comb-cycles/black-box shape/output widths); own executor (`ir/exec.rs`) for differential testing against the AST-level simulator; a per-value `signed` flag on `Bits` (added 2026-09-10, see Decision log) makes `min`/`max`/`abs`/`extend` and comparison signedness exact by construction instead of a best-effort heuristic; `foreach`/`loop` inside a `fn` body or `on`-block fully unrolls at lowering time via const-var-substitution (added 2026-09-22, Task 7) — no residual loop construct reaches `ir::Module`. Resets are per register (`elaborate::Reg::reset_by`): a sync reset lowers to a mux before `Dff.d`, an `async reset` to an `Adff` cell with an `arst` pin; each register uses its own module's reset (spec/07 sections 3.5-3.6) |
| **Optimizer**       | 2–3     | ✅ `ir::opt::optimize`: const fold, mux simplification, dead-cell elimination to a fixpoint (spec/07 section 6); later retiming/sharing                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| **Backends**        | 2       | `mimz_core::backend::verilog`: IR -> structural Verilog-2005, no implicit width/sign rules (spec/07 section 6a); `backend::json`: IR -> Yosys JSON netlist, explicit bit lists, the `mimz build` default (`--netlist verilog` selects the other); `backend::legal_name` for ASCII-legal identifiers. Feeds Yosys in `mimz build`, whose I/O half is the shell module `mimz::build` (`boards`, `pins`, `toolchain`, `flow`; error codes E1501–E1507)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| **Native backend**  | 3       | iCE40 only: techmap → annealing placer → pathfinder router → IceStorm-DB bitstream; validated differentially vs Yosys/nextpnr                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |

## 3. Code Layout (Rust)

A Cargo **workspace** of three crates plus two thin binaries - the `mimz`
CLI and the `mimz-bench` harness. The lib/bin split happened 2026-06-12 when
the LSP arrived; the crate-per-boundary split into `mimz-core`/`mimz-sim`
happened later, once a second non-CLI, non-terminal consumer (the WASM
playground) needed the pure pipeline + simulator without dragging in
`ratatui`/filesystem/terminal code:

- **`mimz-core`** - the pure pipeline (lexer → parser → AST → checker →
  Verilog emitter) plus the tooling modules that never touch a filesystem
  or terminal (`explain`, `lint`, `translate`, `pretty`, `morph`,
  `analysis`, `stdlib`, `version`), plus the pure remainder of `project`
  (the `LoadedFile` struct and `render_diags`/`render_diags_lang`
  diagnostic rendering - no fs I/O, no NFC normalization, no import
  resolution; the shell's `project.rs` does those and re-exports these
  types via `pub use mimz_core::project::{LoadedFile, render_diags,
render_diags_lang};`). Since Phase 2 Step 0 it also owns `elaborate`
  (AST → flat `Design`), `value` (the `Val` bit-vector model), and `comb`
  (the combinational expression evaluator) - `elaborate` was already
  structurally pure, so promoting it (plus the `value`/`comb` it folds
  constants through, and the S0xxx runtime-diagnostic catalog in `diag.rs`)
  lets a future `mimz-core::ir` module consume the same `Design` type
  without depending on the simulator crate.
- **`mimz-sim`** - the event-driven kernel (`sim/kernel.rs`) and supporting
  modules (`harness`, `run`, `vcd`, `trace`, `host`, `wide`) plus the
  in-memory command runner (`runner.rs`), depending only on `mimz-core` -
  including for its `Design` input, via `mimz-core::elaborate` (no longer
  owning elaboration itself; `sim/mod.rs` and `sim/diag.rs` re-export
  `elaborate`/`value`/`comb`/the S0xxx catalog for zero caller churn).
  Defines the `EmulationHost` trait + `Direction` enum (`sim/host.rs`) so
  the simulator can drive hardware peripherals without depending on them.
- **`mimz`** (root `src/`, this crate) - the thin shell: filesystem I/O
  (`project.rs`, `config.rs`), the native hardware-emulation peripherals
  (`emulate/`, feature-gated behind `hw-emulation`, implementing
  `EmulationHost`), the CLI binary, the LSP server, `mimz-bench`, and a
  facade re-exporting `mimz-core`/`mimz-sim` under the same `mimz::…` paths
  that existed before the split (`src/lib.rs`'s crate-map table is the
  authoritative per-module list).

```
mimz/ (workspace root)
├── Cargo.toml
├── lang/keywords.toml              # trilingual table - data, not code
├── crates/
│   ├── mimz-core/
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs                     # pub mod × 19 + REPEAT_BUDGET const
│   │       ├── span.rs                    # byte-offset spans
│   │       ├── diag.rs                    # teaching diagnostics + JSON format (E-code checker catalog + S0xxx sim runtime catalog)
│   │       ├── morph.rs                   # error-language + Tamil inflection
│   │       ├── translate.rs               # keyword reskin between flavors
│   │       ├── pretty.rs                  # AST → source pretty-printer
│   │       ├── explain.rs                 # long-form error code explanations
│   │       ├── lint.rs                    # style/hygiene warnings
│   │       ├── version.rs                 # compiler version + language edition
│   │       ├── stdlib.rs                  # embedded standard library modules
│   │       ├── analysis.rs                # editor symbol index + offset→def/completion
│   │       ├── project.rs                 # LoadedFile + render_diags(_lang) only (no fs I/O)
│   │       ├── bits.rs                    # Bits value: Small(u128)/Wide(Vec<u64>)
│   │       ├── wide.rs                    # limb arithmetic past 128 bits
│   │       ├── width_rules.rs             # shared width/overflow contracts (single source)
│   │       ├── value/                     # bit-vector value model (4 files)
│   │       ├── comb.rs                    # combinational evaluator
│   │       ├── elaborate/                 # AST → flat Design (7 files)
│   │       ├── ast/                       # the ONE shared AST
│   │       │   ├── mod.rs                     # files, modules, decls, statements
│   │       │   ├── expr.rs                    # expressions, patterns, operators
│   │       │   ├── sync_loop_lower.rs         # sync-loop desugaring
│   │       │   ├── sync_prim_lower.rs         # sync CDC double_flop/pulse lowering
│   │       │   ├── foreach_lower.rs           # foreach desugaring
│   │       │   └── builtin_bundles.rs         # valid-bundle ? / ?? synthetic bundles
│   │       ├── lexer/                     # E10xx
│   │       │   ├── mod.rs                     # scanner + newline policy
│   │       │   ├── token.rs                   # token kinds, keyword enum, flavors
│   │       │   ├── keywords.rs                # lang/keywords.toml loader (REQUIRED_KEYS)
│   │       │   └── tests.rs                   # unit tests
│   │       ├── parser/                    # E11xx
│   │       │   ├── mod.rs                     # entry, Parser state + Profile, plumbing
│   │       │   ├── items/                     # file/module/inst/seq/test/func/bundle/extern items
│   │       │   ├── expr.rs                    # precedence climbing, patterns
│   │       │   ├── infer.rs                   # wire type inference (E1117)
│   │       │   ├── pipeline.rs                # `pipeline(...)` expansion (E1118)
│   │       │   └── tests/                     # unit tests, split by topic (16 files)
│   │       ├── emit_verilog/
│   │       │   ├── mod.rs                     # Project symtab, entry, helpers
│   │       │   ├── module/                    # ports, drives, seq, instances, funcs (8 files)
│   │       │   ├── expr.rs                    # expression rendering
│   │       │   ├── kinds.rs                   # self-determined kind classification
│   │       │   ├── self_determined.rs         # self-determined position checking
│   │       │   ├── translit.rs                # Tamil → ASCII identifier pre-pass
│   │       │   ├── testbench.rs               # standalone Verilog testbench gen
│   │       │   └── tests/                     # unit tests (12 files)
│   │       ├── checker/                   # nine passes, E0001–E0912/E1301–E1303
│   │       │   ├── mod.rs                     # entry, Checker state, err plumbing
│   │       │   ├── symbols.rs                 # project tables + duplicates
│   │       │   ├── consteval.rs               # compile-time evaluation
│   │       │   ├── names/                     # names, structure, E0302/E0303 (7 files)
│   │       │   ├── widths/                    # width/type + exhaustiveness (11 files)
│   │       │   ├── drivers.rs                 # single-driver + comb-DAG (E05xx)
│   │       │   ├── clocks.rs                  # clock-domain ownership (E0701)
│   │       │   ├── funcs.rs                   # fn safety (E0801–E0812)
│   │       │   ├── extern_module.rs           # extern-module port-shape and alias validation (E1302–E1303)
│   │       │   └── tests/                     # unit tests, split by topic (12 files)
│   │       └── ir/                        # typed netlist IR (Phase 2)
│   │           ├── mod.rs                     # Module/Cell/CellKind/NetId/Bits types; lower() entry
│   │           ├── lower.rs                   # Design -> Module: cells, mux trees, fn inlining, blackbox
│   │           ├── failure.rs                 # catch(): lowering/optimizer panic -> classified Failure
│   │           ├── opt/                       # optimizer passes (Phase 2)
│   │           │   ├── mod.rs                     # optimize (all passes to a fixpoint) + shared helpers
│   │           │   ├── const_fold.rs              # fold_constants: all-const-input cells -> Const
│   │           │   ├── dead_cell_elim.rs          # eliminate_dead_cells: unread comb cells + their nets
│   │           │   └── mux_simplify.rs            # simplify_muxes: const-select / same-data / same-select bypass
│   │           ├── validate.rs                # 5 checks (drivers/undriven/widths/cycles/blackbox)
│   │           ├── exec.rs                    # IR executor (Val-based) for differential testing
│   │           ├── print_line.rs / parse_line.rs  # line-based text format (round-trips)
│   │           ├── print_sexpr.rs             # s-expr printer (dump-only, no parser)
│   │           └── tests/                     # unit tests, split by topic
│   ├── mimz-sim/
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs                     # pub mod sim/runner; compile_string entry
│   │       ├── runner.rs                  # in-memory command engine (playground)
│   │       └── sim/                       # (P1.5)
│   │           ├── mod.rs                     # module entry; re-exports elaborate/value/comb from mimz-core
│   │           ├── kernel.rs                  # event-driven kernel
│   │           ├── diag.rs                    # shim: re-exports ALL_SIM_CODES/bridge_code/diag_from_bridged from mimz-core::diag
│   │           ├── harness/                   # test block runner (2 files)
│   │           ├── host.rs                    # EmulationHost trait + Direction enum
│   │           ├── run.rs                     # default stimulus
│   │           ├── wide.rs                    # arbitrary-width sim helpers
│   │           ├── vcd.rs                     # VCD waveform writer
│   │           └── trace.rs                   # console trace renderer
│   └── mimz-wasm/                      # WASM playground wrapper, depends on mimz-sim
├── src/                                 # the `mimz` shell crate
│   ├── lib.rs                             # facade: pub mod project/config/emulate + pub use mimz-core/mimz-sim
│   ├── main.rs                            # thin CLI (clap, dispatch, Output)
│   ├── commands/                          # per-subcommand handlers + helpers
│   ├── lsp.rs                             # `mimz lsp` server (BIN-only module, keeps tokio out of the lib)
│   ├── bin/mimz-bench/                    # benchmark harness (docs/code/12): main.rs / metrics/ / html.rs
│   ├── project.rs                         # fs-touching remainder: file loading, LoadError
│   ├── config.rs                          # mimz.toml project defaults
│   ├── emulate/                           # native hw-emulation peripherals (feature-gated: hw-emulation)
│   │   ├── mod.rs                             # peripheral registry
│   │   ├── host.rs                            # shell's EmulationHost impl
│   │   ├── dashboard.rs                       # ratatui live dashboard
│   │   └── led.rs, speaker.rs, uart_rx.rs, uart_tx.rs   # peripherals
│   └── ir/                                # (planned, Phase 2)
├── tests/                               # 23 integration test files
│   ├── examples.rs                        # all 204 examples (english/tanglish/tamil: 45 each, mixed: 44, tamil-pure: 25)
│   ├── cli.rs                             # CLI surface: init / doctor / completions
│   ├── errors.rs                          # broken fixtures, one code per E-code
│   ├── icarus.rs                          # iverilog lint + self-checking TBs + our_simulator_matches_icarus_bit_for_bit (~21 ex)
│   ├── differential_fuzz.rs               # random-program differential fuzz vs Icarus (v1+v2+v3: unsigned/signed/clocked)
│   ├── self_determined_regression.rs      # BUG-19/BUG-20 self-determined-position hoisting regressions
│   ├── extern.rs                          # extern module (Verilog FFI) CLI/config plumbing
│   ├── sim.rs / test_run.rs               # simulator + tick/expect runner tests
│   ├── eval.rs / fmt.rs / translate.rs / morph.rs / grammar.rs / config.rs
│   ├── lsp.rs                             # wire-protocol smoke test
│   ├── docs_sync.rs                       # docs ↔ code staleness guard
│   ├── grammar_sync.rs                    # VS Code grammar ↔ lang/keywords.toml
│   ├── compile_string.rs                  # library API tests
│   ├── stdlib.rs                          # importable std.* library tests
│   ├── wasm_parity.rs                     # WASM ↔ CLI output parity
│   ├── packages.rs                        # qualified cross-file references (a.b.Name)
│   ├── showcase.rs                        # showcase/ demos (web playground, docs site)
│   ├── ir_golden.rs                       # golden IR-text snapshots (tests/golden/ir/)
│   ├── ir_opt_corpus.rs                   # all three IR optimizer passes over every example
│   ├── ir_validation.rs                   # IR validation-rejection fixture corpus
│   ├── golden/                            # pinned .v output per base example (88 .v: 71 module + 17 _tb.v, + 1 .vcd)
│   │   └── ir/                                # golden IR-text dumps (5 fixtures)
│   └── fixtures/
│       ├── errors/                            # the broken corpus (120 .mimz files + e0110_support/ helper)
│       └── ir_errors/                         # broken IR-text corpus (4 fixtures, one per constructible check)
├── benches/
│   └── compile.rs                       # criterion per-phase micro-benchmarks (cargo bench; lexer/parser/checker/emit)
├── fuzz/                                # 4 libFuzzer targets (nightly only)
└── editors/vscode/                      # extension: grammar + LSP client
```

The `mimz-core`/`mimz-sim`/`mimz` workspace split above is the crate split;
no further split is planned unless a new trigger fires (section 5).

### Repository layout

```
min-mozhi/
├── README.md, LICENSE-*, Cargo.toml
├── lang/keywords.toml          # language data (embedded at build time)
├── ROADMAP.md                  # roadmap summary
├── spec/                       # the LANGUAGE - normative, versioned (v0.2)
├── docs/                       # the PROJECT - plan/, log/, archive/, RULES, guide/, code/, source-guide/, audit/, Ideas/
├── src/                        # the shell crate: fs I/O, emulate/, CLI, LSP (tree above)
├── crates/mimz-core/           # pure pipeline + most tooling (tree above)
├── crates/mimz-sim/            # event-driven simulator + runner (tree above)
├── crates/mimz-wasm/           # WASM playground wrapper (depends on mimz-sim)
├── tests/                      # integration tests (23 files)
├── benches/                    # Criterion micro-benchmarks
├── fuzz/                       # libFuzzer targets (4)
├── examples/                   # .mimz programs (english/tanglish/tamil: 45 each, mixed: 44, tamil-pure: 25 = 204)
├── demo/                       # alu + cpu hardware demos
├── editors/vscode/             # VS Code extension (grammar + LSP client)
├── site/                       # Astro documentation website (deployed)
├── tools/test-summary/         # cargo test wrapper (dev helper)
└── .github/workflows/          # CI (ci, deploy-site, release)
```

Separation rule: `spec/` defines the language and outlives any
implementation; `docs/` tracks this implementation and process. Never mix.

Future directories (created when their trigger fires, not before):

| Directory  | Arrives with                                   |
| ---------- | ---------------------------------------------- |
| `stdlib/`  | `.mimz` standard library modules (Phase 4)     |
| `targets/` | board/constraint files (Phase 2 hardware flow) |

## 4. Cross-Cutting Invariants

1. **One AST.** No flavor, keyword, or word-order information survives past the
   parser except as display metadata for diagnostics/fmt.
2. **Spans everywhere.** Every AST node and IR object carries a source span -
   error quality is a core goal, not a feature.
3. **Data over code for language identity.** Keywords (and later error
   catalogs) are data files, so community review never touches Rust.
4. **Safety rules are passes with tests.** Each spec/02 section 6 rule maps to one
   checker module and at least one rejection test.
5. **Differential validation at every new layer.** Simulator vs Icarus (1.5),
   IR vs AST simulation (2, shipped: `differential_fuzz.rs`'s IR-vs-kernel
   leg), native flow vs Yosys/nextpnr (3).
6. **Dumb first, fast later.** Emitters/backends start naive and readable;
   optimization lives in dedicated IR passes, never hidden in emitters.
7. **Pure core, impure shell.** The compiler stages - `lexer`, `parser`,
   `checker`, `emit_verilog`, `sim`, `ast` - are string → string/AST pure: no
   `std::fs`/`env`/`process`, no `tokio`, no globals. All OS coupling lives in
   the CLI shell (`src/commands/`, `main.rs`, `config.rs`, `project.rs`,
   `lsp.rs`, `src/bin/`) and the optional `lsp`/`bench` features. This is what
   lets `crates/mimz-wasm` build the lib with `default-features = false` and run
   the whole pipeline in the browser (`wasm_parity` guards it). Keep it: a new
   OS dependency belongs in the shell, never in a core stage.

## 5. Evolution Triggers (planned inflection points - not emergencies)

The architecture is staged on purpose; each piece below is _correct now_ and
has a known moment when it must change. When a trigger fires, do the listed
move and log it (R3). Letting a trigger pass is how architectures rot.

| Current shape                                            | Trigger                                                                              | Required move                                                                                                                                                                                                                                                                                                |
| -------------------------------------------------------- | ------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| String-based Verilog emitter reading the AST             | Checker lands (work item 4)                                                          | Move all semantic errors (unknown module, port connectivity) out of the emitter into checker passes; emitter only renders                                                                                                                                                                                    |
| ~~Emitter has no width knowledge (`extend` is a no-op)~~ | ✅ FIRED - IR exists (`mimz_core::ir`, shipped 2026-09-04)                           | Not yet done: the Verilog emitter still emits from the AST directly; switching it to emit from typed IR (and demoting the AST→Verilog path to a debug backend) is follow-up work, tracked in `docs/plan/phase-2-ir-synthesis.md`'s Synthesis-path items, not part of the IR itself                           |
| ~~Diagnostics are free-text, no IDs~~                    | ✅ FIRED - every stage's errors carry stable codes (2026-06-12; map in docs/code/06) | Done: codes everywhere; the P1.8 message catalogs key off them                                                                                                                                                                                                                                               |
| ~~Single binary crate~~                                  | ✅ FIRED - LSP + `--json` consumers arrived (2026-06-12)                             | Done: `lib.rs` + thin `main.rs`                                                                                                                                                                                                                                                                              |
| ~~Single lib crate~~                                     | ✅ FIRED - WASM playground needed a dependency-optional-free build (2026-07-09/10)   | Done: 3-crate split along the pure/impure axis - `mimz-core`/`mimz-sim`/shell (section 3 above; landed 2026-07-10). The earlier 6-crate proposal (`mimz-syntax`/`mimz-check`/`mimz-backends`/…) was rejected as over-engineered - no unique deps per stage - and stays un-fired; revisit only on real demand |
| Lexer discards comments/whitespace                       | `mimz fmt` work starts                                                               | Add a trivia-preserving lexing mode; `translate` stays token-level and is unaffected                                                                                                                                                                                                                         |
| Tokens own `String`s, cloned freely                      | Compile time on real projects becomes noticeable (not before)                        | String interning + token indices - contained inside `lexer/`                                                                                                                                                                                                                                                 |
| ~~Emitter semantic checks duplicated per backend~~       | ✅ FIRED - Simulator (P1.5) shipped                                                  | Done: the simulator elaborates from `project.rs` + checker output (`crates/mimz-sim/src/sim/elaborate.rs`); both backends consume the same checked AST                                                                                                                                                       |

## 6. Open Questions (log a Decision when resolved)

- Active-low reset option? (v0.2 supports `reset rst` synchronous and `async reset rst` asynchronous, both active-high)
- Pipeline construct design (`pipeline(stages=N)`)
- Hardware borrow checker / affine types / SMT formal bridge (`prove`)

Resolved 2026-09-04: IR data model, lowering, text formats, and validation
pass shipped (`mimz_core::ir`, Phase 2) - see docs/plan/phase-2-ir-synthesis.md
"IR" section.

Resolved in v0.2:

- Reset style v2: `async reset` shipped (2026-06-17, spec v0.2.12).
- Memories/arrays: `mem` shipped (2026-06-17, spec v0.2.11).
- CDC `sync` construct: `sync.double_flop` and `sync.pulse` shipped (2026-07-20, spec v0.2 section 1.2b).
- External Verilog FFI: `extern module` shipped (2026-07-15, spec v0.2 section 1.5c).
- Tagged unions & structural bundles: shipped (2026-06-28 to 2026-07-17).

Resolved 2026-06-10 (see log + spec v0.2): `import` semantics, `repeat`
generation, signed rules, Rust precedence, logical-op aliases, `.mimz`/`mimz`
naming, test grammar.
