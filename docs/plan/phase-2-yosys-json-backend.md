# Phase 2 - Yosys JSON backend (synthesis v1, phase 2)

> Status: ✅ built 2026-12-12 (default netlist since 2026-12-12; `--netlist verilog` remains). Part of [`phase-2-ir-synthesis.md`](phase-2-ir-synthesis.md)
> "Synthesis path". The IR contract is [`spec/07-ir.md`](../../spec/07-ir.md).

## Goal

A second backend from the same IR: `mimz_core::backend::json`, which emits a
Yosys JSON netlist that Yosys reads with `read_json`. It sits beside
`backend::verilog`, not on top of it.

## Why a second backend

- **Exact mapping.** The Verilog backend renders cells as text and trusts
  Verilog's own width and sign rules (`spec/07` section 6a spends five bullets
  on keeping those from mattering). In JSON every pin is an explicit list of
  net ids, so a width or sign slip is a wrong list, not a silent re-reading.
- **An independent check.** Today the IR-to-Verilog step is checked against
  `ir::exec` only. Two backends that must agree with `ir::exec` _and_ with each
  other catch bugs a single one cannot.
- **A step toward Phase 3.** A JSON netlist is the shape a native techmapper
  would consume or produce.

## Non-goals

- Removing the Verilog backend. It stays as `--netlist verilog` and is the
  oracle the JSON backend is cross-checked against. JSON became the default
  once it matched Verilog on the whole corpus (part 4).
- Any change to the IR. Everything below is a mapping of existing cells.
- Timing constraints, other FPGA families, SystemVerilog.

## Shape

```rust
// crates/mimz-core/src/backend/json.rs   (pure: no files, no processes)
pub fn emit(module: &Module) -> Emitted;
pub fn emit_with_names(module: &Module, names: &ProjectNames) -> Emitted;
```

`Emitted` is the same type the Verilog backend returns (`text`, `top`, `ports`),
so `mimz build` pins ports and names clocks the same way for either. Port and
extern spelling reuses the Verilog backend's allocator (`legal_name`, project
names), so a PCF written for one works for the other. The shared helpers
(`drivers`, `output_pins`) already live in `backend/mod.rs`.

## JSON layout

```json
{"creator": "mimz", "modules": {"Top": {
  "attributes": {"top": "00000000000000000000000000000001"},
  "ports":    {"a": {"direction": "input", "bits": [2, 3]}},
  "cells":    {"c0_add": {"type": "$add", "parameters": {...},
                          "port_directions": {...}, "connections": {...}}},
  "netnames": {"r": {"bits": [7, 8], "attributes": {"init": "00"}}}}}}
```

- IR net `n` is JSON bit `n + 2` (ids 0 and 1 are not used by Yosys's own
  writer, and a bare integer must never collide with the constant strings).
- A constant bit is the string `"0"` or `"1"`. Constants therefore need no cell:
  `Const` lowers to constant bits in whatever reads it. Checked in a spike
  (Yosys 0.33): an output port bit may itself be `"1"`, and two ports may share
  net ids, so an aliased or constant-driven port needs no buffer cell.
- Integer parameters are 32-character binary strings; `top` is set on the top
  module.
- `netnames` carry the source names (`NetInfo::name`) for readable reports, and
  `init` for registers (below).

## Cell mapping

| IR cell                               | Yosys cell                                         | Notes                                                                                                                                                                                        |
| ------------------------------------- | -------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `Add`, `Sub`, `Mul` and `*Wrap` forms | `$add`, `$sub`, `$mul`                             | `Y_WIDTH` = IR `out` width. Operands are extended to it in the connection list (zero or sign extension is re-wiring, no cell), `A_SIGNED = B_SIGNED = 0`. Same rule as `spec/07` section 6a. |
| `Neg`                                 | `$neg`, `A_SIGNED = 1`                             |                                                                                                                                                                                              |
| `Shl`, `Shr`                          | `$shl`, `$shr`                                     | Operand read unsigned. `$shl`'s `Y_WIDTH` is the IR growth width.                                                                                                                            |
| `And`, `Or`, `Xor`, `Not`             | `$and`, `$or`, `$xor`, `$not`                      |                                                                                                                                                                                              |
| `RedAnd`, `RedOr`, `RedXor`           | `$reduce_and`, `$reduce_or`, `$reduce_xor`         | `Y_WIDTH = 1`.                                                                                                                                                                               |
| `LogicAnd`, `LogicOr`, `LogicNot`     | `$logic_and`, `$logic_or`, `$logic_not`            | Non-zero test, as `ir::exec` does. Pinned by a test, not assumed.                                                                                                                            |
| `Eq`, `Ne`                            | `$eq`, `$ne`                                       | Sign-agnostic.                                                                                                                                                                               |
| `Lt`, `Le`, `Gt`, `Ge`                | `$lt`, `$le`, `$gt`, `$ge`                         | `A_SIGNED = B_SIGNED =` the cell's `signed` flag.                                                                                                                                            |
| `Mux`                                 | `$mux`                                             | **Operands swap.** Yosys `Y = S ? B : A`; the IR picks `a` when `sel` is 1. So `A := b`, `B := a`. Confirmed in the spike.                                                                   |
| `Concat`, `Slice`, `Const`            | none                                               | Pure re-wiring of bit ids.                                                                                                                                                                   |
| `Dff { clock, edge }`                 | `$dff`, `CLK_POLARITY` 1 for `Rise`, 0 for `Fall`  | Power-on 0 is `init` on the `q` netname, not a cell parameter.                                                                                                                               |
| `Adff { .., value }`                  | `$adff`, `ARST_POLARITY = 1`, `ARST_VALUE = value` | `init` on `q` as above.                                                                                                                                                                      |
| `Mem`                                 | `$mem_v2` (below)                                  |                                                                                                                                                                                              |
| `BlackBox`                            | a cell whose `type` is `verilog_name`              | `parameters` from the folded params; `port_directions` from `extern_decls`. The companion `.v` is still read with `read_verilog`.                                                            |

### Memories

One `$mem_v2` per `Mem`, with `RD_PORTS` = number of read ports, `WR_PORTS` = 1
(0 for a ROM), `SIZE` = depth, `INIT` = the seed repeated per word, and
**asynchronous** read ports (`RD_CLK_ENABLE = 0`). Yosys's own `memory_dff`
then folds a following register into a synchronous read port, which is how the
registered read becomes block RAM
(`docs/log/2026-12-12.md`, no IR registered-read form needed).

Spike result (Yosys 0.33): a hand-written JSON `$mem_v2` + `$dff` + `$mux` for
a 256 x 8 RAM with a registered read reads back and synthesizes to the same
netlist as the Verilog flow: 1 `SB_RAM40_4K`, 26 `SB_DFF`, 1 `SB_DFFSR`, 14
`SB_LUT4`. `INIT` is a flat bit string (2048 zeros here); the other
parameters took their Yosys defaults (`RD_*_VALUE` all `x`).

Out-of-range reads return `init` (spec/07 section 6a). When `depth` is not
`2^abits`, the backend emits an explicit `$lt` (address against depth) and a
`$mux` on the read data, as the Verilog backend does.

## Flow integration

`mimz build` gains a netlist choice: `--netlist verilog|json` (default
`verilog`), and `[build] netlist` in `mimz.toml`, flag wins. With `json` the
Yosys script is `read_json top.json; ... synth_ice40 -top T ...`. An extern
design still `read_verilog`s the companion files first so the black boxes
resolve. Diagnostics reuse the E150x family; no new codes expected.

## Verification

1. **Unit tests** in `backend/tests.rs` style: one small IR text per cell kind
   (the IR text format is hand-writable), asserting the cell type, parameters
   and the exact connection lists. Includes the `Mux` swap, signed compares,
   sign- and zero-extension, a constant output port, an aliased port.
2. **Yosys accepts it:** `read_json; check -assert` over every corpus module.
3. **Post-synthesis simulation:** add the JSON flow to `tests/synth_flow.rs`'s
   subset, simulated in Icarus against `ir::exec`, exactly as the Verilog flow
   is.
4. **Cross-check:** for each corpus module, the JSON and Verilog flows must
   synthesize to equivalent netlists (same ports; Icarus traces equal on the
   shared stimulus). This is the new, independent signal.
5. **Block RAM pin:** `RamReg` must still map to one `SB_RAM40_4K`, `RamComb` to
   none (the fixtures from the registered-read work).
6. Golden JSON snapshots for a few small designs in `tests/golden/ir_json/`.

## Tasks

- [x] `backend/json.rs`: ports, nets, constants, `netnames`/`init`
- [x] Combinational cells (every row above except `Mem`, `BlackBox`)
- [x] `Dff` and `Adff`
- [x] `Mem` and the out-of-range guard
- [x] `BlackBox` and `extern` parameters
- [x] `mimz build --netlist json` and `[build] netlist`
- [x] Tests 1 to 6 above; docs (guide 11, architecture, spec/07, test map)
- [x] Part 4: `tests/ir_json_crosscheck.rs` synthesizes every corpus module
      (without black boxes, over 200) through both flows and compares Icarus
      traces and ports. Takes about 5 minutes, so it is opt-in locally
      (`MIMZ_CROSSCHECK=1`) and runs in CI.
- [x] JSON becomes the default netlist (2026-12-12).

## What building it found

- **Net numbering was not deterministic.** `ir::lower` allocated an extern's
  output nets in `HashSet` order, so two nets could swap ids between runs. The
  Verilog backend names nets, so it never showed; JSON writes ids and the pll
  golden flaked. Fixed in `ir::lower` (sorted), pinned by a test that fails
  without the fix (`docs/audit/gaps.md`).
- **A ROM is not an empty write port.** Yosys writes a zero-width parameter as a
  single `0`, keeps the `WR_*` pins as empty lists, and drives an asynchronous
  `RD_CLK` with `"x"`. Empty strings are rejected by `check -assert`.
- **Cells and wires share one Yosys namespace.** Cell names are `$`-prefixed
  (Yosys's own convention for generated names) so they never meet a wire name.
- **Shared code.** Port spelling, extern spelling and `base_name` moved from
  `backend/verilog.rs` to `backend/mod.rs`, so a PCF written for one netlist
  fits the other (checked by a test).

## Result

- `tests/ir_json_corpus.rs`: every corpus module emits well-formed JSON, and
  Yosys reads every non-extern one and passes `check -assert` (over 200).
- `tests/synth_flow.rs`: the same 8 designs through both flows, simulated in
  Icarus, match `ir::exec`; a `$mux` operand-swap mutation is caught; block RAM
  is inferred from the JSON flow exactly as from Verilog; `mimz build --netlist
json` makes a bitstream.
- `tests/ir_json_golden.rs`: five goldens in `tests/golden/ir_json/`.

## Risks

- **Yosys version drift.** The spike used 0.33; CI pins the 2026-10-01 OSS CAD
  Suite. `$mem_v2` parameters are the version-sensitive part, so test 2 runs on
  CI's Yosys, not only here.
- **Hand-built `$mem_v2` parameters** are under-documented. Mitigation: the
  spike's parameter set, plus test 2 and the block RAM pin.
- **Wide constants and large `INIT`** make big JSON. Memories are capped at
  `MAX_MEM_DEPTH` (2^16 words), which bounds it.
