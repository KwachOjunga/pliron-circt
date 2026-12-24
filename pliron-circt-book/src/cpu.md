# General-purpose processors

A processor is the machine that can do anything, one step at a time. We have seen a
[small one](processor.md). This chapter asks what makes a *fast* one hard to synthesize,
and why most of it does not compute.

## Where the energy goes

Horowitz gave a famous list for a 45 nm process [[Hor14]](bibliography.md#hor14).
Rounded:

| Operation | Energy |
|---|---:|
| Add two 8-bit integers | 0.03 pJ |
| Add two 32-bit integers | 0.1 pJ |
| Multiply two 32-bit integers | 3 pJ |
| Multiply two 32-bit floating-point numbers | 4 pJ |
| Read 64 bits from an 8 KB cache | 10 pJ |
| Read 64 bits from main memory | 1300 to 2600 pJ |
| **A whole instruction, on an ordinary processor** | **about 70 pJ** |

Look at the first and the last line. An addition costs 0.1 pJ, and the instruction that
asks for it 70. The rest goes into fetching the instruction, finding out what it is,
reading registers, predicting, scheduling and checking. **A general-purpose processor
spends over 99% of the energy of an add on being general.** The numbers are smaller
today, but the ratios are similar, and memory looks even worse.

The two ways to improve on this are the next chapters: share one instruction among many
additions (GPUs), or have no instructions (accelerators).

## What a fast processor contains

A sequential program demands *latency*: the next step waits for this one. So the machine
guesses, and works ahead:

| Part | Its logic | Hard because |
|---|---|---|
| Branch predictor | tables, comparators | must answer within a cycle |
| Decoder | irregular AND-OR logic | instructions of several kinds at once |
| Register file, many ports | mostly wires | area grows with the *square* of the ports |
| Scheduler | compares each result with each waiting input | must select and wake up in one cycle |
| Bypass network | muxes from every unit to every unit | wires grow with the square of the units |
| Adders, multipliers | regular | depth |
| Caches | memory | the largest part, and not logic at all |

"The square" appears twice. It is the reason why processors do not just get wider. With
twice the units, there are four times the bypass wires, and they get longer, too.

## Critical loops

Logic can usually be [pipelined](sequential.md): put registers in the middle and raise
the clock. But a *loop* cannot. If the result of this cycle is needed in the next, one
more register makes the answer late, and the function wrong.

The classic is `add` followed by a dependent `add`. The path goes from the register,
through the bypass mux, the adder, and back to the register. **This loop sets the clock
of the whole processor.** A 64-bit Kogge-Stone adder needs [6
levels](arithmetic.md#check-yourself) plus a few, and it is some of the most carefully
built logic in the world. The scheduler ("wake up and select") is the second such loop.

For everything else there is **retiming**: moving registers across logic, without
changing what the outside sees. If one stage takes 12 units and the next 8, moving a
gate over the register gives 10 and 10. The number of registers may change, and so does
their meaning. A register after the move holds a value that has no name in the source.
This makes the [proof](equivalence.md) harder, because there is no longer a one-to-one
match between registers.

> pliron-circt does not retime. Its registers survive from Verilog to the netlist, and
> its proofs rely on that.

## Synthesis for a processor

- **Datapath or random logic?** An adder has a structure that is worth keeping, down to
  the placement, where bits can sit side by side. A tool that has dissolved it into ANDs
  cannot place it so. Commercial tools therefore recognize arithmetic *first*, and
  choose from a set of architectures, as `synth` does with its [two
  options](arithmetic.md#what-it-costs-in-practice).
- **Several thresholds**, chosen [path by path](silicon.md#one-chip-many-libraries).
- **Clock gating.** Most registers hold their value in most cycles. Instead of a mux
  that writes the old value back, stop the clock to the whole group. It saves the mux
  and the clock's energy. A tool finds the condition in the source: `if (en) q <= d`.
  The clock tree can take a third of the power, so this counts.
- **Memories are macros.** A register file or cache made from flip-flops would be five
  to ten times too large. The `synth` stage can [replace a memory](synth.md#the-passes)
  by an instance of an external block.
- **Dark silicon.** Since [not all of a chip can be on at the same
  time](transistors.md#scaling-and-how-it-ended), it pays to have special units that are
  usually off: for cryptography, for vectors, for matrices. General-purpose processors
  become collections of accelerators.

## Check yourself

<details>
<summary>Why does doubling the clock by pipelining not double the speed of a program?</summary>

Dependent instructions wait for the loop, which takes as long as before. A wrong guess
of a branch costs more cycles, as more stages have to be refilled. And memory has not
become faster.

</details>

<details>
<summary>A register is loaded in 5% of the cycles. What does clock gating save?</summary>

Up to 95% of the clock energy of that register and of the last branch of the tree, less
the cost of the gating cell. A cell is shared by perhaps 8 to 32 bits, to make it
worthwhile.

</details>

**Read more:** [[PH]](bibliography.md#ph); [[HH]](bibliography.md#hh) chapter 7;
[[Hor14]](bibliography.md#hor14).
