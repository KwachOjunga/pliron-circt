# Simulation and gate G1

A compiler for software with a bug gives you a program that you can fix
tomorrow. A compiler for hardware with a bug gives you a box of useless chips. How
can we trust one?

pliron-circt's answer is a series of **gates** (in the sense of a checkpoint, not
of a circuit). At each stage of the flow, an independent tool compares the result
with the original.

| Gate | Compares | How | State |
|---|---|---|---|
| **G1** | Verilog and the imported IR | simulation | works |
| **G2** | Verilog and the AIG | mathematical proof | works |
| **G3** | Verilog and the netlist of real cells | mathematical proof | works |
| **G4** | netlist and the final layout | LVS, DRC, timing | works for R1–R5 |

## What a simulator does

pliron-circt has a simulator of its own, `irsim`, which runs the IR directly. It
is a cycle-by-cycle simulator, and does just what [the two
equations](sequential.md#the-clock) say:

1. **Settle:** compute all the combinational values from the state and the inputs.
2. **Tick:** at the clock edge, all the registers take their next values together.

This is the counter in `irsim`:

```text
{{#include listings/2-simulation.txt}}
```

Look at three places. In cycle 0 the value is unknown, as the reset takes effect at
the *next* edge. In cycle 3 `en` is 0, and the count stays at 2 for one cycle more.
In cycle 17 the count is 15, `wrap` is 1, and then the counter starts again.

### Honest about the unknown

The question mark matters. A lazy simulator would start the register at 0, and the
missing reset in someone's design would go unnoticed. `irsim` picks a value too,
but it *remembers* which bits depend on something that was never specified. Such
bits are not compared, because another simulator could rightly choose otherwise.

## Gate G1

**Verilator** is a widely used open simulator for Verilog. It knows nothing about
pliron-circt. That is precisely what makes it a good judge.

For each reference design, G1 does this:

1. Verilator runs the original Verilog with random inputs, and records every
   input and output in every cycle.
2. The importer translates the same Verilog.
3. `irsim` runs the translation with the recorded inputs.
4. **Every output must match, in every cycle**, for 100,000 cycles in the full run.

The start of the run is then repeated with the design lowered to a strict AIG.

### Who tests the test?

A comparison that always says "equal" also passes. So G1 plants a small bug in each
design, and *must fail*. If it does not notice the bug, the gate itself is broken.
It also limits how many outputs may be skipped as unknown, so it cannot pass by not
looking.

This is a habit worth taking from this project: **never trust a check that you have
not seen fail.**

## The limit of simulation

Our counter has 5 bits of state and input that matter (4 of count and `en`), or 6
with the reset. That is 64 cases, so you can try them all. The [RISC-V
datapath](processor.md) has 1030 bits of state. The number of its states has more
than 300 digits. 100,000 random cycles is, frankly, nothing.

Simulation finds mistakes. It cannot show that there are none. For that, we need
proof.

## Once more, with real delays

At the very end, simulation comes back. The proof says that the netlist of the layout
computes the right values, but not *when*. Timing analysis adds up the delays along
every path, but never computes a value. So for R1 to R4 there is a last check that does
both. **Icarus Verilog** simulates the finished layout with the delay of each cell and
each wire, and the outputs must repeat what the original Verilog did, in every cycle.

Of course this check has to fail once too. With a clock that is twice too fast for the
slowest path, the registers catch values that are still changing, and the outputs are
wrong.

## Check yourself

<details>
<summary>An adder of two 32-bit numbers gives a wrong answer for a single pair of inputs. How likely are 100,000 random tests to find it?</summary>

There are 2<sup>64</sup> pairs, about 1.8 × 10<sup>19</sup>. The chance is about 5
in 10<sup>15</sup>. You would never find it this way.

</details>
