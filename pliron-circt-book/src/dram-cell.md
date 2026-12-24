# DRAM: a bucket that leaks

In 1967 Robert Dennard of IBM found a way to keep a bit with *one* transistor
[[Den68]](bibliography.md#den68). Almost every computer since the 1970s has used it for
its main memory. The cell is so simple that we can follow it electron by electron. That
is worth the effort, since all the odd habits of DRAM follow from it.

## One switch, one bucket

A [capacitor](electronics.md#three-parts) is a bucket for charge. Full is 1, empty is 0.
A transistor is the tap:

<figure>
{{#include figures/dram-cell.svg}}
<figcaption>The DRAM cell. The capacitance of the bit line itself is not built on purpose, but it matters most.</figcaption>
</figure>

How much is in the bucket? It has about 10 fF, and is filled to 1.1 V:

```text
charge    = C × V = 10 fF × 1.1 V = 11 fC
electrons = 11 fC / 1.6 × 10⁻¹⁹ C  = 69,000
```

One bit of your memory is a matter of some 69,000 electrons. (A 1 is stored as a
*positive* charge. So the full cell has 69,000 electrons *too few*, and it is electrons
coming *in* that empty it. This will matter.)

## Reading: a cup poured into a bathtub

We open the tap, and the charge flows out onto the bit line. But that line passes 500 or
more other cells, and has some 80 fF of its own. Pour a cup of hot water into a bathtub,
and try to tell from the bath how hot the cup was. Three tricks make it possible.

**Start in the middle.** Before the read, the bit line is set to *half* the supply, 0.55
V. A full cell now moves it up, and an empty one moves it down:

```text
change = ±0.55 V × 10 / (10 + 80) = ±61 mV
```

**Compare.** Each amplifier has two bit lines. One goes to the open cell. The other
passes only closed cells, and so still rests at 0.55 V. It is the reference.

**Let the amplifier fall over.** It is again a [ring of two
inverters](sram.md#a-ring-that-agrees-with-itself), between the two lines. It starts on
top of the hill, exactly balanced. The 61 mV give it a push, and it rolls down on one
side, all the way to 1.1 V or 0.

<figure>
{{#include figures/dram-read.svg}}
<figcaption>Reading a 1. The solid line is the bit line, the dashed one the cell. Drawn by <code>memory.py</code> from the values in the text.</figcaption>
</figure>

Follow the dashed line. In the second phase, the cell falls from 1.1 V to 0.61 V. Its
bit is gone: **a DRAM read destroys what it reads.** But look what happens next. The tap
is still open when the amplifier drives the line to 1.1 V. So the cell is *filled
again*, to the brim. The read repairs its own damage, provided that we wait until it is
done.

Core memory worked in the same way, by the way. To read a ring, one forced it to 0,
listened whether it flipped, and wrote it back.

## Four phases, three waits

The figure explains three numbers that you find on every memory module:

| Name | What we wait for | Time (DDR4) |
|---|---|---:|
| **tRCD** | sharing, and the first part of amplifying: the data can be used | 14 ns |
| **tRAS** | the cells are full again: the row may be closed | 32 ns |
| **tRP** | the bit lines are back at 0.55 V: another row may be opened | 14 ns |

A row cannot be opened again before tRAS + tRP = **46 ns** have passed. These times are
[resistance times capacitance](electronics.md#why-a-gate-takes-time), and the
capacitance is that of the long bit line. This is why DRAM has become so much larger but
hardly faster. Within eleven years, a bit became 16 times cheaper, while tRCD fell by
only 30% [[Lee13]](bibliography.md#lee13).

## The length of the bit line

Why not make the bit lines short, then?

| Bit line | Change when a full cell is read |
|---|---:|
| 40 fF | 110 mV |
| 80 fF | 61 mV |
| 160 fF | 32 mV |
| 320 fF | 17 mV |

Shorter lines are faster and give a clearer signal. But each needs an amplifier, and an
amplifier can be hundreds of times larger than a cell. DRAM is sold by the bit. So the
line is made about as long as the amplifier can bear. Here is what that looks like:

<figure>
<img src="images/dram-die-1mbit.jpg" alt="A rectangular chip with 32 dark blocks in four rows of eight, separated by bright strips, and with contacts at both ends" width="720" loading="lazy">
<figcaption>A DRAM chip of 1 mebibit, 8.7 mm × 4.0 mm (Micron MT4C1024, about 1989). The dark blocks are the arrays of cells. The strips between them hold amplifiers, decoders and wires. The squares at both ends are the contacts. Photograph: <a href="https://commons.wikimedia.org/wiki/File:MT4C1024-HD.jpg">ZeptoBars</a>, <a href="https://creativecommons.org/licenses/by/3.0/">CC BY 3.0</a>, reduced.</figcaption>
</figure>

<figure>
<img src="images/dram-array-edge.jpg" alt="Under the microscope: fine vertical lines of an array end at a row of repeated circuits" width="640" loading="lazy">
<figcaption>The edge of the arrays in an older chip of 64 kibibit (ZMD U2164C, Dresden). Above, the fine pattern is the cells. Below, the circuits that serve them repeat in step with the columns. Photograph: <a href="https://commons.wikimedia.org/wiki/File:Zentrum-mikroelektronik-dresden_u2164c_infosecdj_mz_nikon20x.jpg">InfoSecDJ</a>, <a href="https://creativecommons.org/licenses/by-sa/4.0/">CC BY-SA 4.0</a>, a small part of the original.</figcaption>
</figure>

## How much may be lost?

An amplifier is not perfect, and lines disturb each other. Say that it needs a push of
at least 25 mV. Which voltage must the cell have kept?

```text
(V − 0.55 V) × 10 / 90 = 25 mV     ->    V = 0.775 V
```

From 1.1 V down to 0.775 V, that is 20,000 electrons, or 30% of the charge. **If 20,000
electrons get into the cell, the 1 becomes a 0.** That is all the reserve there is.
Write it down. We will spend it twice: slowly in the [chapter on
refresh](dram-refresh.md), and quickly in the one on [RowHammer](rowhammer.md).

## Building a bucket in no space

A cell has an area of 6 F², where F is half the distance between the finest lines. At F
= 15 nm this is 0.00135 µm², fifteen times less than an SRAM cell. On such a spot, how
does one place 10 fF?

A flat capacitor of that area, even with an insulator as good as 0.5 nm of glass, would
have 0.1 fF. We need a hundred times more surface. So the capacitor became a **tower**:
a hollow cylinder, some 50 times taller than wide, that stands on top of the transistor.
A wafer carries tens of millions of millions of them, and none may lean over and touch
its neighbour.

The transistor had to change as well. In a small flat transistor, [the gate loses its
grip](transistors.md#short-channels-and-new-shapes), and the bucket would leak at once.
So the gate is *buried*. The word line runs in a trench, and the current must go down,
round it, and up again. This makes the path long though the cell is small. We shall need
this picture for RowHammer.

## SRAM and DRAM side by side

| | SRAM | DRAM |
|---|---|---|
| A bit is | a state of a ring | charge in a bucket |
| Transistors | 6 | 1, and a capacitor |
| Without power | lost at once | lost within seconds |
| With power, left alone | kept | **lost** |
| A read | leaves it in place, with care | destroys and restores it |
| Made in | a logic process | a process of its own |
| Used for | registers, caches | main memory |

## Check yourself

<details>
<summary>A cell holds a 0, and its voltage is 0 V. How does the bit line move?</summary>

Down: (0 − 0.55) × 10 / 90 = −61 mV. The two cases are symmetric because the line starts
in the middle.

</details>

<details>
<summary>What goes wrong if a row is closed after 20 ns instead of 32?</summary>

The data may already have been read correctly. But the cells are not yet full. They
start their next wait with less charge, and may lose the bit before they are refreshed.

</details>

<details>
<summary>Why does a DRAM read always involve the entire row?</summary>

The word line opens all taps of the row. Each cell pours out its charge and must be
restored, whether anybody wants its value or not. So each column needs an amplifier.

</details>

**Read more:** [[Lee13]](bibliography.md#lee13) on the length of bit lines;
[[Den68]](bibliography.md#den68), the patent. The script
[memory.py](https://github.com/KwachOjunga/pliron-circt/blob/main/pliron-circt-book/examples/memory.py)
computes all numbers of this chapter.
