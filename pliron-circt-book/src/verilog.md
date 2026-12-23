# Describing hardware in Verilog

**Verilog** is the most widely used language for describing circuits.
**SystemVerilog** is its modern, larger form, defined by the standard IEEE 1800
[[SV]](bibliography.md#sv). This book uses "Verilog" for both.

Here is the design we follow through the whole book.

```verilog
{{#include ../../v-parser/examples/counter/counter.sv:8:}}
```

## Line by line

**`module counter`** names a piece of hardware, with a list of connections.
Think of it as a component with pins, not as a function that gets called.

**`parameter int WIDTH = 4`** is a number fixed when the hardware is *built*. A
parameter is not a signal. There is no wire that carries "4". It is like
choosing the size of a shirt: once it is sewn, that is that.

**`input logic clk`** and the others are the **ports**, the pins. `[WIDTH-1:0]`
makes `count` a word: bits 3 down to 0. Without it, a port is a single bit.

**`always_ff @(posedge clk)`** says that what follows happens at each *positive
edge* of the clock. The compiler builds registers for it.

**`if (rst) count <= '0;`** resets the counter. `'0` means "all bits 0, however
many there are".

**`else if (en) count <= count + WIDTH'(1);`** counts, but only if enabled.
Because it is in the `else`, reset has priority. `WIDTH'(1)` is the number 1 as
a word of `WIDTH` bits. If neither condition holds, nothing is assigned, and a
register that is not assigned keeps its value.

**`assign wrap = en && (count == '1);`** is combinational logic, connected
permanently. `'1` means "all bits 1", so 15 here. `wrap` is 1 in the cycle in
which the counter is about to go from 15 back to 0.

## Two kinds of assignment

Within `always_ff`, use `<=`, the **nonblocking** assignment. Within
`always_comb` (a block of combinational logic) use `=`, the **blocking** one.
The reason is easiest to see with a swap:

```verilog
always_ff @(posedge clk) begin
  a <= b;
  b <= a;
end
```

With `<=`, all the right-hand sides are read *first*, and then all registers
change together. `a` and `b` swap, just as two real registers with crossed
wires do. With `=`, the first line would change `a` before the second line
reads it, and both would end up with the old `b`. Cummings's well-known paper
[[Cum00]](bibliography.md#cum00) shows how badly this can go wrong.

## Traps

Verilog was created to *simulate* circuits, and only later used to build them.
So it is easy to write something that simulates but makes no sense as
hardware.

### The accidental latch

```verilog
{{#include ../examples/latch.sv}}
```

What is `q` when `en` is 0? The code does not say, so by the rules of the
language `q` keeps its old value. That needs memory, but there is no clock
here. The result is a **latch**, a clockless storage element that causes
timing trouble, and that the author almost never wanted. pliron-circt refuses
it:

```text
{{#include listings/latch-error.txt}}
```

The repair is to say what happens otherwise, for example with `q = '0;` before
the `if`.

### The value called x

Verilog simulation has four values for a bit: 0, 1, `z` (nobody drives the
wire) and `x` (unknown). A real wire has no `x`. It is a note to say "the
simulator cannot tell" or "the designer does not care". Synthesis tools and
simulators treat it differently, and bugs hide in the gap.

pliron-circt's model has only 0 and 1. Where a designer writes `x` to mean "I do
not care", it picks 0 and leaves a mark, `x_assumed`. Where `x` would have to be
*compared*, it reports an error.

### Things that are not hardware

`#10` (wait ten time units), `$display` (print) and `initial` blocks are for
test programs. A compiler for real circuits must refuse them or ignore them on
purpose. The part that can be built is called the **synthesizable subset**.
pliron-circt writes down its subset in detail, and one rule stands above the
others: *nothing is ever dropped without an error*.

## Check yourself

<details>
<summary>How many flip-flops does the counter need with <code>WIDTH = 4</code>?</summary>

Four, one for each bit of `count`. `wrap` is combinational and needs none.

</details>

<details>
<summary>If <code>en</code> is 0 while <code>count</code> is 15, what is <code>wrap</code>?</summary>

0. The counter is not about to wrap, as it is not going to count.

</details>

**Read more:** [[HH]](bibliography.md#hh) chapter 4 on hardware description
languages; [[SV]](bibliography.md#sv) for the last word on any detail.
