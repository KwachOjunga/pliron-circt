# Reading Verilog: the importer

The program `v-parser` turns Verilog text into the `hw`, `comb` and `seq`
dialects. This is what it makes of our [counter](verilog.md):

```text
{{#include listings/1-import.txt}}
```

It is worth reading slowly, since each line says exactly one thing:

| Line | Meaning |
|---|---|
| `module counter(...)` | The ports. `clk` is a *clock* and `rst` is a *reset*. They are no longer plain bits |
| `count: i4 = reg(...)` | A 4-bit register. At each edge of `clk` it takes `%1`, unless `rst` is 1, when it takes 0 |
| `wrap: i1 = and en, %2` | The output `wrap` |
| `%0: i4 = add count, 4'd1` | The adder |
| `%1: i4 = mux en ? %0 : count` | Enabled: the sum. Not enabled: the present value, "keep" |
| `%2: i1 = icmp eq count, 4'd15` | The comparison (`icmp eq` is "integer compare, equal") |
| `out count, wrap` | What the output ports are connected to |

This is the [loop from the clock chapter](sequential.md#the-clock): a register,
and logic that computes its next value from its present one.

Two things happened that are easy to miss. The parameter is gone: `WIDTH` was
worked out, and only `i4` is left. And "if nothing is assigned, keep the value"
has become *visible*, as the second choice of the mux.

This is a compact notation made for reading. The IR itself has more detail:

<details>
<summary>The same module, in full</summary>

```text
{{#include listings/1-import-full.txt}}
```

The constant `-1` is `1111`, our 15. As we saw, the wires [do not know the
difference](bits-and-gates.md#negative-numbers).

</details>

## The steps inside

| Pass | What it does |
|---|---|
| 1 Command line | Collects the list of files |
| 2 Load | Reads the files |
| 3 Parse | Turns each text into a tree, by the grammar of SystemVerilog |
| 4 Resolve | Builds one table of all the modules |
| 5 Liveness | Starts at the top module, and finds which modules are really used |
| 6 Elaborate | Works out parameters, and turns each module into a plan of registers and logic |
| 6b Link | Decides what is a clock and what is a reset, checks the whole design, and joins the modules together |
| 7 Emit | Writes the plan as IR |
| 8 Verify | Runs the verifiers |

The structure is borrowed from *mold*, a program that joins compiled files into
applications very quickly. The trick is to have a few simple passes over many
independent items. Files can be parsed at the same time on several processor
cores, and so can modules be elaborated. Errors are sorted at the end, so the
result is the same however many cores took part.

### Elaboration

**Elaboration** turns a description with parameters into concrete hardware. If a
design uses `counter` once with `WIDTH = 4` and once with `WIDTH = 8`, there are
two different modules after elaboration. Loops that generate hardware
(`for ... generate`) are unrolled: a loop that runs 31 times makes 31 copies.

### From `if` to mux

The hardest part is to turn an `always` block, which *looks* like a sequence of
steps, into logic without steps. The importer walks through the block and keeps
a note for each variable: "at this point, its value is this wire". At an `if`,
it goes through both branches separately, then joins the two notes with a mux:

```text
if (en) q = a;          note after the first branch:   q is a
else    q = b;          note after the second branch:  q is b
                        joined:                        q is  mux en ? a : b
```

If one branch has no value for `q`, then either `q` is a register, which keeps
its value, or it is an accidental latch, which is an error.

### Clocks and resets are special

In Verilog a clock is just another bit. In the IR it has its own type, and
from there on nobody can add a clock to a number by mistake. The importer
finds out what is a clock by looking at how it is used: `posedge clk` in an
`always_ff`.

A synchronous reset is harder, because in Verilog it looks like any other
`if`. So you tell the tool, with `--reset rst --reset-kind sync`. If you do
not, `rst` is treated as ordinary logic. The result behaves the same, but has a
mux where it could have had a register with a built-in reset.

## Saying no

A construct is accepted only if it means the same thing to a simulator and to
a synthesis tool. Everything else is an error, with a place in the file and a
code that you can look up:

| Code | Problem |
|---|---|
| FE202 | `x` used where its value would matter |
| FE301 | Two drivers for one variable |
| FE303 | A combinational loop |
| FE304 | An accidental latch |
| FE402 | A clock used as data |
| FE404 | More than one clock (not supported yet) |
| FE604 | An instance of a module that nobody defined |

A tool that quietly ignores what it does not understand is far more dangerous
than one that refuses. The wrong chip looks exactly like the right one.

The complete list is in
[`docs/frontend_subset.md`](https://github.com/KwachOjunga/pliron-circt/blob/main/docs/frontend_subset.md).

## Check yourself

<details>
<summary>In the listing, the register uses <code>%1</code>, which is defined two lines further down. Why is this not an error?</summary>

A module body is a graph region. The lines are parts of a circuit that all work
at once, so their order means nothing.

</details>
