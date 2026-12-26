# 4 - Signals: Ports, Wires, and Registers

A module is made of **signals**. There are a handful of kinds, and the difference
between two of them - `wire` and `reg` - is the single most important distinction
in hardware design.

## Ports: `in` and `out`

Ports are a module's connection to the outside world.

```mimz
module Half {
  in  a: bit
  in  b: bit
  out sum:   bit
  out carry: bit

  sum   = a ^ b
  carry = a & b
}
```

Inputs are readable; outputs must be **driven** exactly once. An undriven output
is an error (`E0502`), and so is one driven twice (`E0501`).

## `wire`: combinational signals

A `wire` is a named piece of combinational logic - a value that is always equal
to its driving expression, recomputed continuously. Declare it with a type and a
driver:

```mimz
wire doubled: bits[9] = x + x
```

The type can be left out when the expression already says it:

```mimz
wire doubled = x + x       // bits[9], from the widths of x
```

The compiler works the type out from the signals declared **above** the wire:
a name, `+ - *` (which grow by the usual lossless rule), the same-width
operators, comparisons, joins `{a, b}`, slices with plain-number bounds,
`extend`/`signed`/`unsigned`, a memory read, `if`/`match`. For anything else (a
bare number, a shift, a function call, an instance output) it stops with
`E1117` and you write the type. The checker still checks the expression
against the type it worked out, so a mix-up is an ordinary width error.

Output ports, by contrast, are declared in the port list and driven combinationally:

```mimz
out t: bits[8]
t = a & b
```

Either way a combinational signal has exactly one driver. Combinational logic must not form a
loop - `wire w: bits[8] = w + 1` is rejected as a cycle (`E0504`).

## `pipeline`: a value that arrives late on purpose

A long chain of logic limits how fast the clock can run. Cutting it with registers
shortens each piece, at the price of **latency**: the result appears a few cycles
after the inputs. `pipeline` writes those registers for you:

```mimz
wire product = pipeline(a * b, stages = 3, clock = clk)
```

`product` is `a * b` delayed by 3 rising edges of `clk`: it reads 0 for the first
3 cycles after reset, then follows the inputs 3 cycles late. `stages` is a plain
number from 1 to 256 and `clock` is required. It must be a wire's whole value.
The module needs a `reset`, because the inserted registers are cleared by it.
The compiler only inserts the registers (after the logic, where a synthesis
tool's retimer can move them); it does not promise a faster clock.

## `reg`: registers (memory)

A `reg` is a register: it **remembers** a value between clock edges. Because real
flip-flops power up in a known state, every `reg` must declare a **reset value**
right where it is defined:

```mimz
reg count: bits[8] = 0
```

The reset value is fixed before the hardware runs, so it is built from literals,
`const`s and parameters, never from a signal (`E0201`). To load a runtime value,
assign it in an `on` block.

Leaving the reset value off is an error (`E0301` / `E1104`). A `reg` is only ever
updated inside a clocked block, with the `<-` operator (next section, and
[chapter 8](08-sequential-logic.md)).

> **ASIC caveat.** The reset value is also emitted as an `initial` seed - the
> same reasoning `mem`'s own caveat below states, extended to every register
> in the language: simulators and most FPGA synthesis tools honor an
> `initial` directly, but a real ASIC has no defined power-on default and an
> ASIC synthesis flow will not honor one (BUG-65/BUG-69, `docs/audit/bugs.md`
>
> - this widened F-5/BUG-32's original memory-only scope to every `reg`). The
>   synchronous reset path (`on`-block, `<-`) is unaffected either way - this
>   only matters for a design read before its first reset pulse. If a design
>   targets ASIC, assert reset before relying on any register's value, rather
>   than on its declared default alone. `mimz compile` notes this in the
>   generated Verilog's header whenever a `reg` is present.

## `mem`: memories (register arrays)

A `mem` is an addressable array of registers - a RAM or register file. Declare it
with an element type, a depth, and a mandatory power-on init value:

```mimz
mem m: bits[8][4] = 0      // 4 cells of 8 bits, every cell seeded to 0
```

The type reads `bits[W][DEPTH]`: each cell is `bits[8]` and there are `4` of them.
Like a `reg`, a memory must declare its init value - leaving it off is an error
(`E1104`) - because every cell powers up in a known state; a memory needs no
separate reset line. It cannot read a signal (`E0201`).

> **ASIC caveat.** The init value is emitted as an `initial`-block seed loop,
> which simulators and most FPGA synthesis tools honor directly - but a real
> ASIC has no defined power-on RAM content, and an ASIC synthesis flow will
> not honor an `initial` value the way FPGA block RAM does (BUG-32,
> `docs/audit/bugs.md` - the same caveat applies to every `reg`'s own reset
> value, see the `reg` section above). If a design targets ASIC, add an
> explicit clocked load/reset path for anything that must start in a known
> state, rather than relying on `mem`'s own init value. `mimz compile` notes
> this in the generated Verilog's header whenever a `mem` is present.

Access a `mem` by index. Writes happen on the clock (with `<-`, inside an `on`
block); reads are combinational (with `=`):

```mimz
on rise(clk) {
  if we {
    m[waddr] <- wdata      // clocked write to one cell
  }
}

rdata = m[raddr]           // combinational read
```

You index into a memory to read or write a cell - you cannot assign the whole
memory at once. The usual assignment-kind rule applies:

- `<-` to write a cell on the clock;
- `=` only in a combinational read context;
- misuse is `E0505`.

A given memory must be written from exactly one `on` block (`E0503`).

## `clock` and `reset`

Sequential modules declare a clock, and any module with registers needs a reset:

```mimz
clock clk
reset rst
```

`clock` is its own type - you cannot read it as data (`E0403`), and `on rise(x)`
requires `x` to actually be a clock (`E0109`). `reset` is **synchronous and
active-high by default**: on a rising clock edge, if reset is asserted, every
register snaps back to its declared reset value. Prefix `async` -
`async reset rst` - for an asynchronous reset that clears the registers the
instant it is asserted, without waiting for the clock (see
[chapter 8](08-sequential-logic.md)).

## The two assignment operators: `=` vs `<-`

This is the rule that prevents the classic Verilog blocking/non-blocking bug.
Min-Mozhi makes the distinction _syntactic_:

| Operator | Used for                  | Where                        |
| -------- | ------------------------- | ---------------------------- |
| `=`      | driving a `wire` or `out` | combinational (outside `on`) |
| `<-`     | updating a `reg`          | clocked (inside `on rise`)   |

```mimz
module Counter {
  clock clk
  reset rst
  out count: bits[8]

  reg value: bits[8] = 0

  on rise(clk) {
    value <- value +% 1   // <- updates a register on the clock edge
  }

  count = value           // = drives an output combinationally
}
```

Using the wrong one is caught and explained:

- `=` on a register, or `<-` on a wire → `E0505`;
- `<-` outside an `on` block → `E1105`;
- `=` inside an `on` block → `E1106`.

You physically cannot write the blocking/non-blocking mix-up that bites Verilog
beginners.

## Quick reference

| Kind     | Keyword (en) | Holds state? | Driven with | Reset value? |
| -------- | ------------ | ------------ | ----------- | ------------ |
| input    | `in`         | no           | (external)  | -            |
| output   | `out`        | no           | `=`         | -            |
| wire     | `wire`       | no           | `=`         | -            |
| register | `reg`        | **yes**      | `<-`        | **required** |
| memory   | `mem`        | **yes**      | `<-` (cell) | **required** |
| clock    | `clock`      | -            | -           | -            |
| reset    | `reset`      | -            | -           | -            |

Next: [operators](05-operators.md).
