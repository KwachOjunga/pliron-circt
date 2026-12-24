# From the cell to the module

We can read one row of cells. A computer wants 64 bytes at some address, out of
billions, and it wants the next 64 already. This chapter climbs from the row to the
module in your computer, and finds out why the *order* of requests decides the speed.

## The ladder

<figure>
{{#include figures/dram-tree.svg}}
<figcaption>What lies between a request and a cell, for an ordinary DDR4 module of 8 GB.</figcaption>
</figure>

Climb it from below:

- Some 512 **rows** share one set of bit lines and amplifiers. This is a **subarray**,
  as long as a bit line can be.
- Many subarrays form a **bank**. To the outside, a bank looks like one large array with
  *one* open row. The amplifiers that hold this row are called the **row buffer**.
- A chip has 16 banks or more. They share the pins, but each opens and closes its rows
  for itself. While one is busy, others can work.
- A chip has few pins. This one gives only 8 bits at a time. So eight chips work in step
  and give 64 bits together. This is a **rank**. A command goes to all eight, and each
  opens the *same* row. So the row, seen from outside, has 8 × 1 KB = 8 KB.
- One or more ranks sit on a **module** (DIMM), and hang on a **channel** of 64 data
  wires.
- The **memory controller** at the other end is a part of the processor. It alone
  decides what happens when.

<figure>
<img src="images/dimm.jpg" alt="A long green circuit board with a row of black chips, a label, and gold contacts along the lower edge" width="720" loading="lazy">
<figcaption>A memory module of 8 GB for servers. Under and beside the labels are 18 DRAM chips, on both sides of a register chip in the middle. The label says <em>1Rx4</em>: one rank, made of chips that each give 4 bits. So 16 chips carry the 64 bits of data. The other two carry 8 bits for correcting errors. Photograph: <a href="https://commons.wikimedia.org/wiki/File:Samsung_8GB_DDR4-2400_ECC_Registered_RDIMM_M393A1G40EB1-CRC0Q_-_front_view.jpg">ITEagle Europe, Sebastiaan Broekhoven</a>, <a href="https://creativecommons.org/licenses/by-sa/4.0/">CC BY-SA 4.0</a>, cropped.</figcaption>
</figure>

## Four commands

A DRAM chip understands very little:

| Command | Meaning | In the cells |
|---|---|---|
| **ACTIVATE** bank, row | open a row | word line on; share, amplify, restore |
| **READ** or **WRITE** bank, column | move 8 steps of data | from or to the amplifiers |
| **PRECHARGE** bank | close the row | word line off; lines back to one half |
| **REFRESH** | [keep the bits alive](dram-refresh.md) | several rows are opened and closed |

READ does not touch the cells at all. The data already wait in the amplifiers. WRITE
turns some amplifiers over, and they push the new value into the open cells.

## Three kinds of access

What does it cost to read 64 bytes? That depends on *what the bank did before*:

| Situation | Commands | Time |
|---|---|---:|
| **row hit**: the right row is open | READ | 16 ns |
| **closed**: no row is open | ACTIVATE, READ | 30 ns |
| **row conflict**: another row is open | PRECHARGE, ACTIVATE, READ | 44 ns |

(DDR4-3200, inside the memory alone. The way through the processor adds as much again.)
A processor of 4 GHz could have worked for 175 cycles during a conflict.

The difference is even greater when many requests follow each other:

| Pattern | Data in each second |
|---|---:|
| always the open row | 25.6 GB |
| always a new row, spread over many banks | 12.2 GB |
| always a new row *of the same bank* | 1.4 GB |

Same chip, same number of bytes, and a factor of 18. The last line is the 46 ns of a
[row cycle](dram-cell.md#four-phases-three-waits). In the middle line, a different limit
holds: opening rows draws so much current that only four may be opened within 21 ns.

This is why "random access memory" is a misleading name. **DRAM is fast when you stay in
a row, and when you spread the rest over the banks.**

## Which address goes where?

The controller cuts the address into fields. Two ways, for the same 8 GB:

```text
A:   row (16 bits) | bank (4) | column (10) | byte (3)
B:   bank (4) | row (16 bits) | column (10) | byte (3)
```

Read a large table from start to end. With A, after 8 KB the next *bank* is used, whose
row can be opened in advance. With B, it is the next row of the *same* bank, a conflict
each time. But no choice is good for all. A program that jumps in steps of exactly 128
KB meets the same bank every time under A. So real controllers mix some row bits into
the bank number with XOR gates.

Remember that this map exists, and that programs do not see it. **Two addresses that
look far apart may be neighbours in silicon.** The chip may even number its rows
differently inside.

## The controller has to choose

Several requests are waiting. Which one goes first? The oldest would be fair. But a
younger one that hits the open row is three times faster. The usual rule is called
**FR-FCFS** [[Rix00]](bibliography.md#rix00):

1. requests that hit an open row first,
2. among them, the oldest first.

This gives the most data for all together. It is not fair, however. A program that walks
through one row hits all the time, and keeps another one waiting that jumps about. When
many cores share a memory, the controller must balance speed against fairness. Mutlu's
lectures devote several weeks to this one question [[MutC]](bibliography.md#mutc).

It must also decide *when to close a row*. Leave it open, and the next hit is fast.
Close it early, and the next conflict is avoided. Nobody knows the future, so it
guesses.

And it must keep dozens of timing rules at each step, or bits are lost. The DRAM does
not check. It trusts the controller fully. Breaking the rules on purpose is how
researchers make [ordinary chips compute](pim-in-practice.md).

## Bandwidth is not latency

- **Latency** is how long you wait for *one* answer.
- **Bandwidth** is how much arrives in each second once it flows.

More channels and faster pins give bandwidth, and money can buy them. Latency is the [RC
of a bit line](dram-cell.md#the-length-of-the-bit-line), and money hardly helps.
[GPUs](gpu.md) and [accelerators](accelerators.md) can wait, so they buy bandwidth. HBM
stacks DRAM chips on each other and gives 1024 wires or more to each stack. A single
access in HBM takes about as long as in DDR.

A program that follows a chain of pointers is limited by latency alone. Each address is
known only when the last answer has come. At 90 ns for each step, it reads 11 million
values in a second, however wide the channel is.

## The full warehouse

Compare what a chip moves inside with what comes out. One ACTIVATE brings 8 KB to the
amplifiers of a rank. The channel carries 64 bytes in 2.5 ns, and would need 320 ns for
all of it. Sixteen banks can do this at once, and each contains many subarrays that
could do it too. **Inside, a memory has hundreds of times more bandwidth than outside.**
The processor waits at the door of a full warehouse.

This is the promise behind [logic in memory](logic-in-memory.md).

## Check yourself

<details>
<summary>A matrix of 8-byte numbers is stored row by row, 1024 numbers each. Why is adding up a <em>column</em> so much slower than adding up a row?</summary>

A matrix row fills 8 KB, exactly one DRAM row. Along it, nearly every access is a hit,
and eight numbers arrive with each block. Down a column, every number lies in another
DRAM row, and of each block of 64 bytes only 8 are used.

</details>

<details>
<summary>A second module is put on a <em>second</em> channel. What gets better?</summary>

The bandwidth doubles, and there are twice as many banks, so conflicts become rarer. The
latency of a single request on an idle machine stays the same.

</details>

<details>
<summary>Why does a rank open the row in all its chips, when one byte is wanted?</summary>

The chips share the command wires, and each holds only a part of every word. Without all
of them there is no complete word.

</details>

**Read more:** [[MutD]](bibliography.md#mutd) and [[MutC]](bibliography.md#mutc);
[[Kim12]](bibliography.md#kim12), whose second section explains subarrays very clearly;
[[Rix00]](bibliography.md#rix00).
