# Computing with DRAM: the work of SAFARI

Much of what is known about computing in DRAM comes from one place: the **SAFARI** group
of Onur Mutlu at ETH Zürich, and before that at Carnegie Mellon University. For more
than ten years its members have followed one thought. Data movement costs more than
computation, so the memory should do part of the work [[Mut19]](bibliography.md#mut19),
[[Mut22]](bibliography.md#mut22).

They divide the field in two:

| | Processing **using** memory (PuM) | Processing **near** memory (PnM) |
|---|---|---|
| What computes | the memory cells, by their own physics | ordinary logic, placed beside the cells |
| Natural task | the same simple operation on thousands of bits | small programs on local data |
| Main limit | few kinds of operation | room and heat for logic in a memory chip |

"Processing in memory" (PIM) means both. This chapter is about the first kind, in the
order in which the ideas arose. Each solves a problem that the one before it left open.
[The next chapter](pim-in-practice.md) has the second kind, and the experiments on real
chips.

## Step 1: copy a row without reading it

How does a computer copy a page of 4 KB? It brings every byte to the processor and sends
it back. Nothing is computed.

Recall [how a row is read](dram-cell.md#reading-a-cup-poured-into-a-bathtub). ACTIVATE opens the row,
the cells nudge the bit lines, and the sense amplifiers drive the lines fully to 0 or 1.
The amplifiers now hold the whole row. What happens if we open a *second* row at this
moment? Its cells are connected to lines that are driven hard. A cell of 10 fF has no
chance against that, so it takes the value of the line. **The first row has been copied
to the second.**

That is **RowClone** [[Ses13]](bibliography.md#ses13): ACTIVATE source, ACTIVATE target,
PRECHARGE. By the authors' numbers for 4 KB:

| | Time | Energy in the memory |
|---|---:|---:|
| Over the memory bus | 1046 ns | 3.6 µJ |
| RowClone, inside one subarray | 90 ns | 0.04 µJ |

About 12 times faster, with 74 times less energy. To clear a page, copy a row of zeros.

The physics also gives the limit. Both rows must share the same sense amplifiers, which
means that they lie in the same **subarray**, a block of some 500 to 1000 rows. Between
two banks, the authors' slower method gains only a factor of two in time.

## Step 2: compute with three rows

**Ambit** [[Ses17]](bibliography.md#ses17) adds the [majority of three
rows](logic-in-memory.md#dram-three-rows-at-once). We have seen the physics. What
matters to a compiler is the *machine* that it defines, so let us look closely
[[Ses19]](bibliography.md#ses19).

To open three arbitrary rows, a chip would need three complete row decoders. That is too
expensive. So Ambit reserves a few rows for computing, and only these can be opened
together:

<figure>
{{#include figures/ambit.svg}}
<figcaption>A subarray of Ambit. Only the six compute rows can be opened together.</figcaption>
</figure>

**NOT** needs a trick. A sense amplifier drives two lines: the bit line, and another one
with the opposite value. A **dual-contact cell** (DCC) has two transistors, one to each
line. Write it through the second one, and it stores the *inverse*. Read it through the
first, and out comes NOT.

A small decoder translates 16 reserved addresses into sets of rows. `~DCC0` is the
inverting side of `DCC0`:

| Address | Opens | Address | Opens |
|---|---|---|---|
| B0 to B3 | T0, T1, T2, T3 (one each) | B10 | T2, T3 |
| B4, B5 | DCC0, ~DCC0 | B11 | T0, T3 |
| B6, B7 | DCC1, ~DCC1 | B12 | **T0, T1, T2** |
| B8 | ~DCC0, T0 | B13 | **T1, T2, T3** |
| B9 | ~DCC1, T1 | B14 | **DCC0, T1, T2** |
| | | B15 | **DCC1, T0, T3** |

And there is only one instruction worth the name, `AAP x, y`: ACTIVATE x, ACTIVATE y,
PRECHARGE. It takes about 80 ns on DDR3 if done plainly. If `x` is one row, this is a
copy. If `x` is a triple, the amplifiers settle to the majority, and *that* is what gets
copied to `y`. An AND of two rows becomes:

```text
AAP A,  B0        T0 := A
AAP B,  B1        T1 := B
AAP C0, B2        T2 := 0
AAP B12, R        R  := maj(T0, T1, T2) = A AND B
```

Four commands, and three of them only move data. The authors remark that "standard
compilation techniques" could remove some of the copies. That remark opened the next
step.

## Step 3: compile any function

With AND, OR and NOT one can build everything, but not *well*. **SIMDRAM**
[[Haj21]](bibliography.md#haj21) treats the subarray as a target for synthesis. It is a
compiler flow in three steps. Readers of this book will know the first two.

**Step 1, logic synthesis.** Write the operation with ANDs, ORs and NOTs. Replace each
AND by `maj(x, y, 0)` and each OR by `maj(x, y, 1)`. Then shrink this [majority
graph](cost.md#majority-has-its-own-algebra) with the algebra of Amarù, Gaillardon and
De Micheli. A full adder drops to three majorities.

**Step 2, allocation.** Give each operand of each majority a compute row, and write the
command sequence. The method is modelled on *linear-scan register allocation*. Two
things make it harder than for a processor: a majority destroys its operands, and there
are only six rows. Then join commands: two copies from the same source become one if an
address such as B10 opens both targets, and a majority followed by a copy of its result
is one `AAP`.

**Step 3, execution.** The finished sequence, a **µProgram** of at most 128 bytes, is
kept in memory. A small unit in the memory controller plays it when the processor issues
an instruction such as "add these two arrays".

Numbers lie *vertically*: bit 0 of 65,536 numbers in one row, bit 1 in the next. So one
µProgram adds 65,536 pairs. The program for one bit is repeated for each bit, and the
carry just stays in a row.

### An addition, command by command

How long is the program for one bit? We can find out ourselves. Let a program try all
sequences of commands, shortest first, on the machine above. It may move only values
that are of use: the operands, the constants, and the majorities that the sum needs.
There is nothing with seven commands or fewer. With eight:

```text
AAP a,   B4        DCC0 := a
AAP b,   B12       T0, T1, T2 := b
AAP c,   B10       T2, T3 := c
AAP B14, c         DCC0, T1, T2 := maj(a, b, c). This is the new carry,
                   and it goes to the carry's row, for the next bit
AAP B1,  B5        DCC0 := NOT carry
AAP a,   B9        DCC1 := NOT a, and T1 := a
AAP B15, B2        T2 := maj(NOT a, b, c)
AAP B14, sum       sum := maj(NOT carry, a, T2)
```

Take a pencil and follow one column with a = 1, b = 0, c = 1. It is worth it. Each trick
of the machine is used: a copy that fills three rows, another that stores a value and
its inverse together, and majorities that reuse what the last one left behind.

One rule is easy to miss. During an `AAP`, the first row is still open when the second
opens. `AAP B14, B5` looks clever, as it would store the carry already inverted. But
then `DCC0` is open on *both* sides, and joins the bit line to its own inverse: a short
circuit. The model of the machine must forbid it, or the search proudly returns a
program that no chip can run.

For *n* bits: 8*n* commands, and one more to clear the first carry. **8*n* + 1 is
exactly the number that the SIMDRAM paper gives for addition.** The script
[`pum.py`](https://github.com/KwachOjunga/pliron-circt/blob/main/pliron-circt-book/examples/pum.py)
runs this program on a model of the subarray, for all pairs of 6-bit numbers.

Some more of the paper's numbers of commands:

| Operation on *n* bits | Commands | For *n* = 32 |
|---|---:|---:|
| Greater than | 3*n* + 2 | 98 |
| Equal | 4*n* + 3 | 131 |
| Choose one of two | 7*n* | 224 |
| Add, subtract | 8*n* + 1 | 257 |
| Maximum | 10*n* + 2 | 322 |
| Multiply | 11*n*² − 5*n* − 1 | 11,103 |

Multiplication grows with the *square*. At 80 ns, one takes almost a millisecond, though
for 65,536 columns together. With 16 banks, and over 16 operations, the authors report
88 times the throughput of a processor and 5.8 times that of a graphics card, with 257
and 31 times less energy.

## Step 4: rows that are too wide

65,536 columns are a blessing only if there are 65,536 equal tasks. The group measured
how often this is so. In the loops that a compiler could vectorize, over a set of real
programs, just **0.11%** were long enough to fill a row.

**MIMDRAM** [[Oli24]](bibliography.md#oli24) therefore opens only part of a row. A row
physically consists of many **mats** of 512 to 1024 columns each. Give each mat its own
small switch, and different mats can run different operations. The machine turns from
SIMD into MIMD. It also gets cheap connections between columns, for sums over an array.

The second half of the work is a *compiler*, built on LLVM. It finds loops that can be
vectorized, chooses how many mats each needs, and schedules independent operations side
by side. On twelve programs, the authors report 34 times the performance of SIMDRAM, for
about 1% more chip area.

## Step 5: numbers in another form

A long carry chain costs a bit-serial machine dearly. Two answers:

- **Proteus** [[Oli25]](bibliography.md#oli25) looks at the *data*. A 32-bit variable
  often holds small numbers, so it computes only the bits that matter. It keeps several
  programs for each operation, spreads the bits of one number over several subarrays so
  that they work in parallel, and for wide numbers it uses a **redundant** form, in
  which a carry moves by at most two places.
- **PolyPUM** [[Sgo26]](bibliography.md#sgo26) goes further. No single way of writing
  numbers is best for all loops. Its compiler chooses among eight for each loop, by
  solving an optimization problem that includes the cost of converting. The rest is
  decided while the program runs.

For logic synthesis this is a familiar lesson in a new place: [the choice of
adder](arithmetic.md) matters more than polishing the gates.

## Two other ways

**Look it up.** **pLUTo** [[Fer22]](bibliography.md#fer22) uses DRAM for what it does
best, storing. Write the results of a function into rows, one row for each input value.
Then sweep through these rows. Each column compares the row's number with its own input,
and keeps the result when they match. For complicated functions of few bits, reading a
table beats computing. An FPGA rests on [the same idea](fpga.md).

**Use flash.** In NAND flash, dozens of cells are connected *in series*, and current
flows only if all of them conduct. Sense many at once, and you have the AND of all of
them in one step. Strings on the same bit line are *in parallel*, which gives an OR.
**Flash-Cosmos** [[Par22]](bibliography.md#par22) showed this on 160 real chips. It
stores the operands with extra care, since a wrong bit in storage would go straight into
the result.

And a machine that fails can be useful too. Open four rows with contradicting data, and
the sense amplifier has no majority to find. It falls to one side by chance.
**QUAC-TRNG** [[Olg21]](bibliography.md#olg21) makes random numbers this way, in
ordinary DDR4 chips.

## What to take along

| Work | The problem it solves | What it needs from a compiler |
|---|---|---|
| RowClone | copying | place both rows in one subarray |
| Ambit | AND, OR, NOT | order copies and majorities |
| SIMDRAM | any operation | **majority synthesis, row allocation** |
| MIMDRAM | short loops | vectorize, choose widths, schedule |
| Proteus, PolyPUM | long carries | choose the form of numbers |
| pLUTo | complicated functions | cut a function into tables |

The right column gets longer with each row. From Ambit to Proteus, the extra circuits
took less than 2% of the chip, by the authors' numbers. The progress has come mostly
from **better compilation**.

## Check yourself

<details>
<summary>Why can RowClone copy only within a subarray at full speed?</summary>

The copy happens through the sense amplifiers. Rows in different subarrays do not share
them.

</details>

<details>
<summary>What does <code>AAP C1, B2</code> followed by a majority of T0, T1 and T2 compute?</summary>

T2 is 1, so two of three are reached if T0 or T1 is 1. It is an OR.

</details>

<details>
<summary>Why does the program not write <code>AAP a, B9</code> as two commands, <code>AAP a, B7</code> and <code>AAP a, B1</code>?</summary>

It could, and the result would be the same. But B9 opens both rows, so that one copy
does the work of two. This kind of saving is what SIMDRAM's second step looks for.

</details>

**Read more:** [[Mut22]](bibliography.md#mut22) for an overview by the group;
[[Ses19]](bibliography.md#ses19) for DRAM explained from the cell up;
[[Haj21]](bibliography.md#haj21) for the compilation.
