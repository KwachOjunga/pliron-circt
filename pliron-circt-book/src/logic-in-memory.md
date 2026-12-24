# Logic in memory

We have seen that a memory row holds thousands of bits, side by side, that [every read
opens all of them](memory-arrays.md#the-parts-of-an-array), and that [almost none leave
the chip](dram-system.md#the-full-warehouse). What if we could compute on whole rows,
*without taking them out*? This chapter shows that three common kinds of memory can do
so. Each has its own natural gate. For each we look at addition, and so arrive at a new
kind of synthesis, in which the result is not a netlist but a **program**.

## SRAM: two rows at once

In a [normal read](sram.md#the-cell), one word line is on, and the cell pulls down one
of its two bit lines, BL if it holds a 0 and BLB if it holds a 1. Now switch *two* word
lines on. Each bit line is precharged high, and stays high only if *neither* of the two
cells pulls it down:

- BL stays high only if both cells hold 1: that is **a AND b**.
- BLB stays high only if both hold 0: that is **a NOR b**.

Two gates from one read, for all columns at once, and nobody designed them in. The word
lines must be driven gently, or a cell could be overwritten by the other. Jeloka and
others showed this on a real chip in 2016 [[Jel16]](bibliography.md#jel16).

A NOR of these two results gives XOR. So with one flip-flop for the carry, and a few
gates below each column, one can add **bit by bit**: numbers are stored *vertically*,
one bit in each row. One step handles bit 0 of all columns, the next one bit 1:

```text
in each step, in every column:
    both    = a AND b            from BL
    neither = a NOR b            from BLB
    half    = both NOR neither   = a XOR b
    sum     = half XOR carry
    carry   = both OR (half AND carry)
```

An addition of 32 bits takes about 32 steps. That is slow. But a cache has many
thousands of columns, and all work together. Eckert and others turned the caches of a
server processor into such a machine, on paper, and worked out that it could run neural
networks [[Eck18]](bibliography.md#eck18).

## DRAM: three rows at once

Recall that a DRAM cell is read by [mixing its
charge](dram-cell.md#reading-a-cup-poured-into-a-bathtub) with that of the bit line, at
half the supply. Open *three* rows together. If two or three of the cells are full, the
line ends above one half. If none or one is full, it ends below:

| Cells that hold 1 | The bit line moves by |
|---|---:|
| 0 | −150 mV |
| 1 | −50 mV |
| 2 | +50 mV |
| 3 | +150 mV |

(Cells of 10 fF, a line of 80 fF, 1.1 V.) The sense amplifier decides, and writes the
result back into all three rows. This is the **majority** of three rows, for 8000 or
more columns at a time. With a third row of all 0 it is an AND, and with all 1 an OR.

Seshadri and others built a whole system on this, **Ambit**
[[Ses17]](bibliography.md#ses17). For NOT they use the fact that a sense amplifier has
the inverted value on its other side. The change costs about 1% of the chip's area. In
simulations, simple operations on whole rows became 32 times faster and used 35 times
less energy than on a conventional system, as nothing travels.

Mind the catch. *The three rows are destroyed*, as each now holds the result. So the
operands must first be copied into spare rows. A copy also takes a double activation. An
AND thus needs [four such steps](processing-in-dram.md#step-2-compute-with-three-rows).
**In this technology, copying costs more than logic**, and synthesis has to minimize
copies.

## Resistive memories: gates by current

In an array of [memristors](memory.md#the-memristor), let a low resistance be 1 and a
high one 0. The state *is* the operand, and the operation writes its result as a state.
This is called **stateful logic**. Borghetti and others showed the first form in 2010.
It was the implication, `NOT p OR q` [[Bor10]](bibliography.md#bor10).

**MAGIC** [[Kva14]](bibliography.md#kva14) is easier to grasp. Take two input cells side
by side, and an output cell in series with them, which has first been set to 1. Apply a
voltage. If either input is 1 (low resistance), enough current flows through the output
cell to flip it to 0. If both are 0, hardly any flows, and it stays 1. The output is the
**NOR** of the inputs.

As the input and output cells lie in one row, and the voltage is applied to *columns*,
the same NOR happens in *every row at once*.

A full adder takes nine NORs:

```text
n1 = NOR(a, b)       n4 = NOR(n2, n3)      n7   = NOR(c, n5)
n2 = NOR(a, n1)      n5 = NOR(n4, c)       sum  = NOR(n6, n7)
n3 = NOR(b, n1)      n6 = NOR(n4, n5)      cout = NOR(n1, n5)
```

A 32-bit addition: 32 × 9 = 288 steps. At 10 ns each, that is about 3 µs, terribly slow.
With 1000 rows in each of 1000 arrays, it is a million additions in 3 µs, or one every 3
picoseconds.

A third style, used by the **PLiM** computer [[Gai16]](bibliography.md#gai16), writes a
cell with voltages on both of its lines. Its new state becomes `R := maj(P, NOT Q, R)`.
The *old state* takes part in the vote. With constants it gives AND, OR, NOT and copy.

## A synthesis problem of a new kind

Put the three side by side:

| | SRAM | DRAM | Resistive |
|---|---|---|---|
| Natural gate | AND, NOR of two rows | majority of three rows | NOR, or majority with the old state |
| Inputs survive | yes | **no** | yes for NOR, the target does not for PLiM |
| The result appears | below the array | in the rows | in a cell |
| Costs | steps | steps, copies | steps, cells, **wear** |

We have an AIG or a [majority graph](cost.md#lever-1-the-primitive), and want... not
cells and wires, but a *sequence of steps* and a *place for each value*. Compare it with
what you know:

| Netlist for a chip | Program for a memory |
|---|---|
| all gates work at the same time | one gate at a time, over a million rows |
| area = number of gates | area = the largest number of values *alive* at one time |
| delay = depth | delay = **number of gates** (plus copies) |
| sharing a gate costs fanout | sharing keeps a value alive longer |

The second line of the right column is well known to those who write compilers. It is
**register allocation**: values with a limited life must share a limited number of
places. If they do not fit, recompute or spill.

Here is a tiny example: `y = (a | b) & (c | d)`, by NORs. As `NOR(NOR(a,b), NOR(c,d))`
it takes three steps, and three cells for results. With a longer formula, the *order*
matters. If a value is finished and used at once, its cell can be used again. The order
that keeps the fewest values alive is found by starting each time with the side that
needs more cells. (For trees, this is Sethi and Ullman's rule from 1970, for registers
of a processor.)

Existing tools do just this:

- **SIMPLER** [[Ben20]](bibliography.md#ben20) starts from logic optimized with standard
  tools and mapped to NOR. It orders the NORs and reuses cells so that a whole function
  fits into *one row*. Then every row can do another instance.
- The **compiler for PLiM** by Soeken and others [[Soe16]](bibliography.md#soe16) starts
  from a majority graph, and rewrites it so that each step has exactly one inverted
  input, as the hardware likes. It also spreads the writes evenly, as cells wear out.

Observe how far depth has lost its importance. An adder for a chip is made fast by
[Kogge-Stone](arithmetic.md#the-fast-adder), with more gates and less depth. In a memory
it is the *worst* choice, because each gate is a step. The humble ripple-carry adder
wins.

## An honest account

Do not believe anyone who quotes only the internal bandwidth.

1. **An operation in memory is not cheap.** To charge a whole row, or to switch a
   memristor (0.1 pJ or more), costs more than a CMOS gate by a factor of a hundred or
   more. 288 NORs at 0.1 pJ are 29 pJ for an addition that costs 0.1 pJ in CMOS. It pays
   *only because the data did not move*, as that would have cost far more.
2. **Data must lie right.** Both operands in the same columns, aligned, and vertically
   in the bit-serial styles. To rearrange them may cost all the gain.
3. **Errors.** The 50 mV in the DRAM table must survive cells that differ from each
   other. The usual error-correcting codes do not survive an AND: the code of `a AND b`
   is not the AND of the codes.
4. **Wear.** At 10⁹ writes per cell and 10⁸ operations per second, a resistive cell
   lasts ten seconds. The work must be spread, or the material must improve.
5. **Little parallelism, little gain.** Column by column, it is one slow computer. It
   needs a million equal tasks.

What suits it: searching, comparing and filtering large tables, bitmaps, encryption, the
matching of DNA sequences, networks with weights of one or two bits. What does not:
everything with many branches or few data.

In products, the more modest *near-memory* form comes first: small arithmetic units
beside the DRAM banks. Samsung and SK hynix have shown such chips for years. Samsung's
version for low-power memory was reported in August 2026 to be planned for [mass
production as early as
2027](https://www.trendforce.com/news/2026/08/26/news-samsungs-4nm-gaia-could-mark-first-pim-commercialization-in-ai-pcs-mass-production-as-early-as-2027/).
Computing with the cells themselves is still research.

## Three chapters on DRAM

DRAM deserves a closer look. It is the memory that every computer has most of, its
natural gate is the majority that synthesis already understands, and a group of
researchers has worked for over ten years to make it compute. Three more chapters
follow:

1. [Computing with DRAM](processing-in-dram.md): the methods of the SAFARI group, from
   copying one row to compiling whole programs.
2. [From papers to real chips](pim-in-practice.md): logic beside the memory, experiments
   on DRAM from the shop, and what stands in the way.
3. [What pliron-circt can do for it](pim-pliron.md): how far this compiler takes us
   today, with an experiment, and what its roadmap adds.

## Check yourself

<details>
<summary>Compute XOR with NORs only. How many steps?</summary>

Five: `n1 = NOR(a,b)`, `n2 = NOR(a,n1)`, `n3 = NOR(b,n1)`, `n4 = NOR(n2,n3)`, which is
XNOR, and `NOR(n4,n4)`.

</details>

<details>
<summary>Why is a carry so cheap in DRAM?</summary>

The carry of a full adder *is* the majority of a, b and c. One triple activation
computes it for the whole row.

</details>

<details>
<summary>How do you copy the inverse of Q into a cell with <code>R := maj(P, NOT Q, R)</code>?</summary>

First set R to 0. Then use P = 1: maj(1, NOT Q, 0) = NOT Q.

</details>

**Read more:** [[Ses17]](bibliography.md#ses17); [[Ben20]](bibliography.md#ben20);
[[Soe16]](bibliography.md#soe16); [[IW18]](bibliography.md#iw18).
