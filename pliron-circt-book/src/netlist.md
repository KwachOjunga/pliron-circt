# Real cells: Liberty and the netlist dialect

So far the design could be made in any factory. Now we choose one.

## The cell library

A factory's rules and models are published as a **process design kit**, or
**PDK**. pliron-circt uses **SKY130**, a 130-nanometre process from SkyWater whose
kit is open to everybody [[SKY]](bibliography.md#sky). Its high-density library
of standard cells is called `sky130_fd_sc_hd`, and has 428 cells in the version
used here.

A **standard cell** is a small finished piece of layout. All have the same
height, so that they can stand in rows like books on a shelf. The names tell you
what they are:

| Name | Function |
|---|---|
| `nand2_1` | NAND with 2 inputs, in the weakest of its strengths |
| `nand2_4` | the same, about four times as strong |
| `a21oi_1` | **A**ND of 2, **O**R with 1, **I**nverted: `~((A1 & A2) \| B1)` |
| `dfrtp_1` | a D flip-flop with an asynchronous reset |

Why several strengths? A wire has to be charged with electricity, like a bucket
filled with water. A stronger cell fills it faster, but is larger, and is itself
harder to drive.

## Liberty: the catalogue

The **Liberty** format describes the cells in text. A simplified entry:

```text
cell (nand2_1) {
  area : 3.7536;
  pin (A) { direction : input; }
  pin (B) { direction : input; }
  pin (Y) {
    direction : output;
    function : "(!A) | (!B)";
    timing () { ... }          tables: how long, for how much load
  }
}
```

`(!A) | (!B)` is NAND, by De Morgan's law. There is one file for each **corner**:
a combination of temperature, voltage and luck in manufacturing. A chip must work
in the slow corner *and* in the fast one.

pliron-circt's reader, `read_liberty`, turns such a file into the dialect described
below. A test loads all 428 cells, and compares the function of each one with a
second, independent calculation, for every input. Delays stay in the file. Tri-state
cells, which can let go of a wire, cannot be described by AND and NOT, so they become
black boxes, and the reader says so.

## Technology mapping

**Mapping** covers the AIG with cells. Keutzer's DAGON
[[Keu87]](bibliography.md#keu87) made the classic comparison with compilers for
software. Those cover an expression with the instructions of a processor, and
here we cover a graph of logic with the cells of a library. In both cases, one
large piece may do the work of several small ones, and the question is which
cover is the cheapest.

Take `~((a & b) | c)`. With simple cells it needs an AND and a NOR. With `a21oi`
it needs one cell.

pliron-circt leaves this step to ABC for now. Here is what ABC makes of the
counter's AIG file, with real cells:

{{#include listings/cells.md}}

From 29 ANDs to 17 cells. In the last column `!` is NOT, `&` is AND and `|` is
OR. Notice that they are all inverting gates (NAND, NOR,
NOT and mixtures of these), as [promised](bits-and-gates.md#where-transistors-come-in).
The four flip-flops are not in this table, since ABC was only asked about the
logic.

pliron-circt calls ABC itself and reads the answer back into the `netlist`
dialect. It cuts out the logic between the registers, so ABC never sees a
register, a clock or a reset. Then it checks the answer: every cell must be in the
library, and every pin must exist and be connected. For the five reference designs
a test puts each cell's function back in place of the cell, and ABC proves
that the result still equals the design before mapping.

Some cells must not be used even though their function would fit, such as those
meant for chips with several power supplies. The flow keeps a list of them.

## Flip-flops

ABC did not see the registers, so pliron-circt maps those itself. Each bit becomes
one flip-flop cell. Which one depends on its [reset](sequential.md#starting-up-reset):

| The bit | The cell |
|---|---|
| no reset | `dfxtp_1`, a plain flip-flop |
| asynchronous reset to 0 | `dfrtp_1`, which has a *clear* pin |
| asynchronous reset to 1 | `dfstp_1`, which has a *set* pin |
| synchronous reset | `dfxtp_1`, with ordinary gates in front of it |

The last line may surprise. sky130 has no flip-flop with a synchronous reset, and
needs none. Such a reset only matters at the clock edge, so "if reset, then 0" can be
ordinary logic. An asynchronous reset must act *between* clock edges, and no logic in
front of the flip-flop can do that. It needs a pin.

There is one more trap. The clear pin of `dfrtp_1` is active-low. If the design's
reset is active-high, an inverter must go in between. One that is forgotten gives
a chip that is reset all the time, except when it should be.

## Constants and buffers

Two things are left before every part of the design is a real cell.

**Constants.** A pin that is always 1 or 0 is not simply wired to the power supply, as
a voltage spike could damage the thin transistor behind it. A **tie cell** provides the
constant instead. In sky130 it is `conb_1`.

**Buffers.** An output can only drive so many inputs before it becomes slow. The number
of inputs on a wire is its **fanout**. A reset may go to a thousand flip-flops. So
pliron-circt puts buffers in between, in a tree: with at most 16 readers for each, a
thousand flip-flops need 63 buffers, those need 4 more, and the reset itself drives only
those 4. The clock gets a tree too, but the place-and-route tool builds that one,
because it knows where the cells are.

## Handing the netlist over

The next tool, OpenROAD, reads the netlist as Verilog. It is a very plain kind of
Verilog: no `+`, no `if`, only parts and the wires between them. This is one line of the
counter:

```verilog
sky130_fd_sc_hd__nand2_1 u2 (.A(count[0]), .B(en), .Y(n2));
```

Read it as: take a part of the type `nand2_1`, call it `u2`, connect its pin `A` to bit 0 of
`count`, its pin `B` to `en`, and its output `Y` to the wire `n2`.

Names need care. A part that happens to be called `wire` would confuse the reader, as
that word has a meaning in Verilog. pliron-circt writes it as `\wire `, which says "this is
only a name", and refuses names that cannot be written safely.

> **Not built yet.** A mapper of our own for the logic is planned for later.

## The netlist dialect

A **netlist** is a list of cells and connections. The dialect has these parts:

| Operation | Meaning |
|---|---|
| `netlist.library` | A catalogue of cells |
| `netlist.cell_def` | One entry: pins, area, class, and its function as `and_inv` operations |
| `netlist.cell` | One cell, placed in the design |
| `netlist.tie` | A constant 0 or 1. On a chip this is a cell too |

Four NANDs make an XOR. In a notation simplified for reading:

```text
hw.module @xor2(%a: i1, %b: i1) -> (y: i1) {
  %n1 = netlist.cell @nand2_1 (%a, %b)   {instance = @u1}
  %n2 = netlist.cell @nand2_1 (%a, %n1)  {instance = @u2}
  %n3 = netlist.cell @nand2_1 (%b, %n1)  {instance = @u3}
  %y  = netlist.cell @nand2_1 (%n2, %n3) {instance = @u4}
  hw.output %y
}
```

### Logic or object?

At the AIG level, two equal nodes are merged without a thought. Here that is
**forbidden**. Two NANDs with the same inputs are two physical objects. Perhaps
there are two on purpose, each driving wires in a different corner of the chip.
The level has changed, so the rules have changed: a `netlist.cell` is a *thing*,
not a formula.

### Checks

`check_netlist` compares each cell with the catalogue: right number of pins,
clocks only on clock pins, no combinational loops. While mapping is under way, a
module may contain both `and_inv` and cells. `is_fully_mapped` tells when no
unmapped logic is left.

## Check yourself

<details>
<summary>Check that four NANDs give XOR for a = 1, b = 0.</summary>

n1 = ~(1 & 0) = 1. n2 = ~(1 & 1) = 0. n3 = ~(0 & 1) = 1. y = ~(0 & 1) = 1. And
1 XOR 0 is 1.

</details>

**Read more:** [[DM]](bibliography.md#dm) on cell-library binding;
[[Keu87]](bibliography.md#keu87); [[WH]](bibliography.md#wh) for the cells
themselves.
