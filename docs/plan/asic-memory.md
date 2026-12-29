# ASIC support for `mem`, including SRAM

**Status:** approved 2026-12-29 for 0.5.0. Not started.

**Resolves:** [BUG-32](../audit/bugs/bug-31-40.md).

**Rule kept:** no undefined value ever reaches your logic.

## 1. The problem

A `mem` gets its starting value only from a Verilog `initial` block. FPGA tools
honour it; ASIC tools ignore it, and `reset` does not clear memory.

A hand-made test, a 4-cell memory starting at 5 and a register starting at 7,
read after one reset:

| Verilog                                   | Memory | Register |
| ----------------------------------------- | ------ | -------- |
| As generated today                        | `05`   | `07`     |
| `initial` lines removed (as ASIC sees it) | `xx`   | `07`     |
| Reset loop added by hand                  | `05`   | `07`     |

Registers are already safe: they reset, and a register that is never assigned is
a compile error. The test used Icarus and generic Yosys synthesis, not an ASIC
cell library.

## 2. Three kinds of memory

Syntax is a proposal. These are permanent language choices, so decide them first.

```mimz
mem rom:  bits[8][16]   = 0            // as today: value set at power-on
mem regs: bits[8][4]    = 0 on reset   // reset restores every cell
mem buf:  bits[8]?[256]                // each cell knows if it was written
```

### 2.1 Power-on value (existing)

- Meaning unchanged. FPGA output unchanged.
- On ASIC, allowed only when the memory is never written. It is then emitted as
  constant logic.

### 2.2 `on reset`

- While `reset` is high at the clock edge (at once, for `async reset`), every
  cell takes the starting value.
- The module must declare a `reset`.
- A write in the same cycle as reset is ignored, as for registers.
- Built from flip-flops, so for small memories only. In the hand test a 4 x 8
  memory went from 73 to 90 generic cells.

### 2.3 `?` cells

- A read gives `bits[W]?`: a value or nothing.
- One valid bit per cell. Reset clears the valid bits, not the data. A write sets
  the bit.
- **Safety detail:** `.data` can be read without looking at `.valid`, so the
  hardware must force `.data` to 0 when the cell is not valid. Without this an
  undefined value could still reach logic. The cost is one gate per data bit per
  read port.
- The module must declare a `reset`.
- An out-of-range read gives "nothing".

## 3. The rule that enforces safety

A new `mimz compile --target asic` (default stays `fpga`) rejects a memory that
is written and relies only on a power-on value:

```text
error: memory `regs` starts from a power-on value, which an ASIC does not have
help: add `on reset`, or declare the cells optional: `mem regs: bits[8]?[4]`
```

The error code is assigned when the work is done. `mimz build` targets FPGAs and
keeps today's behaviour; it must refuse the new forms clearly until it supports
them.

## 4. SRAM without writing `extern`

Possible, with the compiler inserting the SRAM block.

- **FPGA:** register the read (`r <- m[addr]`) and the tools can infer block RAM.
  Whether they do depends on the tool and the reset on `r`; check the synthesis
  report.
- **ASIC:** synthesis does not turn an array into SRAM. A target settings file
  would name the vendor block and its pins, and the compiler would instantiate it
  in place of the array.

Conditions for a memory to map to SRAM:

- Reads are registered (one clock of delay). A combinational read cannot map.
- Cells are `?` or otherwise have no starting value. SRAM cannot be preloaded.
- Port count fits the vendor block (often one write and one read).
- A memory that does not fit is a compile error, never a silent fall-back to
  flip-flops.

Open points: the settings file format, how a registered read's own reset value is
kept when the SRAM output has none, and behaviour when one address is read and
written in the same clock. Each needs a design before coding.

## 5. Work plan

| Step | Content                                                                |
| ---- | ---------------------------------------------------------------------- |
| 1    | `--target asic`, the rejection rule, `on reset`, a no-`initial` test   |
| 2    | `?` cells in the checker, simulator and Verilog, with the data masking |
| 3    | Guide, examples and changelog; vendor SRAM through `extern` documented |
| 4    | Automatic SRAM insertion from a settings file                          |

Step 1 alone resolves BUG-32. Each step needs a spec update and version bump.

Step 4 starts only when every point in section 7 is specified.

## 6. Tests

- Synthesise with every `initial` removed, apply reset, and compare with
  `mimz test`.
- Every kind of memory with sync and async reset.
- A `?` cell read before any write gives `valid = 0` and `data = 0`.
- The rejection rule, including writes from a `loop` and inside `repeat`.
- A later, separate check: one demo design through an open-source ASIC flow.

## 7. Points a review found, to settle before coding

1. **Collision.** Masking unwritten cells does not cover an SRAM that returns
   undefined data when one address is read and written together. The settings
   file must state the block's behaviour; refuse the mapping unless it returns
   the old value or the compiler can prove there is no collision.
2. **Valid-bit timing.** With a registered read, the valid bit must be delayed
   with the data.
3. **BUG-160 comes first.** `r <- buf[a]` into a `bits[8]?` register does not
   build today. Reset only the register's valid flag.
4. **Size.** Valid bits cost one flip-flop per cell. Set a size limit, or clear
   them one per clock after reset and report `ready`.
5. **ROM.** `= 0` gives every cell one value, so a never-written memory is a
   constant. Add per-cell contents, or warn.
6. **Standard library.** The FIFO writes a memory that has a power-on value, so
   `--target asic` would refuse it. Port it in step 1.
7. **Registers.** `--target asic` also drops the register `initial` lines, which
   otherwise hide a missing reset in simulation.
8. **Where the target lives.** `mimz check` and the editor must apply the rule,
   so the target is also a `mimz.toml` setting.
9. **SRAM ports.** Count reads and writes; require provably exclusive access on a
   single-port block; define what the output holds when reading is off; one
   clock per port.
10. **Test and power pins.** Every pin of the vendor block is connected or tied
    off, else it is an error.
11. **FPGA block RAM.** `on reset` prevents it (not yet confirmed by synthesis).
    Warn above a size.

## 8. Not covered

ASIC work may also need active-low reset, `inout` pins, clock gating and test
logic. None of these is part of this change.

## 9. Decisions

Approved: the `on reset` and `?` forms, `--target asic`, and SRAM insertion in
0.5.0. Still to choose: the Tamil and Tanglish spellings.

The other new safety checks are [GAP-28](../audit/gaps.md).
