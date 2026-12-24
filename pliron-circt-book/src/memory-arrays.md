# A grid of bits

Most of the area of a modern chip is memory, and most of its energy goes into moving
data to and from it. Yet memory is often taught as a box: an address goes in, a word
comes out. This part opens the box. We start with a single bit, and end with chips that
compute inside their memory. You need [gates](bits-and-gates.md),
[registers](sequential.md), and the four ideas from [Charge, voltage and
current](electronics.md).

## What a memory is

A memory is a long row of numbered boxes. It can do two things:

- **read**: "What is in box 5?"
- **write**: "Put 1 into box 5."

The number is the **address**. With n bits of address we can name 2ⁿ boxes. Note what is
*missing*: we cannot ask for all boxes at once. A [register](sequential.md) shows its
content all the time, on wires of its own. A memory cell stays silent until it is asked.
**That is the bargain.** We give up seeing everything, and may share the wires in
return.

## Why a grid?

Let us store 1,048,576 bits, one *mebibit*. The simplest arrangement is one long line of
cells, with one *select* wire for each. That makes a million wires. Besides, the shared
wire that brings the answer out would run past a million cells. At 50 nm for each cell
it is 5 cm long.

[A wire is a resistance and a capacitance](electronics.md#why-a-gate-takes-time), and
both grow with its length. So its delay grows with the *square* of its length:

| Arrangement | Select wires | Delay of the bare wire |
|---|---:|---:|
| one line of 1,048,576 cells | 1,048,576 | 3.5 µs |
| a square of 1024 × 1024 | 1024 + 1024 | 0.003 ns |

A grid wins by a factor of a million. So all memories are grids, and the grid is much
older than the chip. Here is one that you could hold in your hand:

<figure>
<img src="images/core-plane.jpg" alt="A square frame with four woven patches of wires and tiny black rings, with contacts on all four sides" width="480" loading="lazy">
<figcaption>Core memory, the main memory of computers from the 1950s to the 1970s. This plane holds 32 × 32 = 1024 bits. Photograph: <a href="https://commons.wikimedia.org/wiki/File:KL_CoreMemory.jpg">Konstantin Lanzet</a>, <a href="https://creativecommons.org/licenses/by-sa/3.0/">CC BY-SA 3.0</a>, cropped.</figcaption>
</figure>

<figure>
<img src="images/core-close.jpg" alt="Close view of small black rings, each at the crossing of a horizontal and a vertical wire, with a red wire running diagonally through them" width="560" loading="lazy">
<figcaption>The same kind of plane from close by. Each ring is one bit, magnetized one way round or the other. Horizontal and vertical wires choose a ring, and the red wire senses it. Photograph: <a href="https://commons.wikimedia.org/wiki/File:KL_CoreMemory_Macro.jpg">Konstantin Lanzet</a>, <a href="https://creativecommons.org/licenses/by-sa/3.0/">CC BY-SA 3.0</a>, cropped.</figcaption>
</figure>

Everything that we need is visible: cells, wires in two directions to choose one, and a
wire that listens.

## The parts of an array

In a chip, the same grid looks like this:

<figure>
{{#include figures/array.svg}}
<figcaption>An array of 5 rows and 6 columns, while its third row is read.</figcaption>
</figure>

- A **word line** runs along each row. When it is on, *every* cell of the row connects
  itself to its bit line.
- A **bit line** runs down each column. All cells of a column share it, so only one of
  them may speak at a time.
- The **row decoder** turns the row address into one word line that is on. It is a set
  of [AND gates](combinational.md), one for each row.
- The **sense amplifiers** listen to the bit lines. A cell is tiny, and the line is
  long, so what arrives is faint.
- The **column multiplexer** picks the few columns that were asked for.

A read is then a short story in five steps:

```text
1. split the address into a row and a column
2. the decoder switches on one word line
3. each cell of that row changes its bit line a little
4. the sense amplifiers turn the small change into a clean 0 or 1
5. the multiplexer sends the wanted bits out
```

Look at step 3. We asked for one word, and the *entire row* answered. The hardware
cannot do otherwise, since all cells of a row hang on one word line. **Keep this fact.**
Speed, waste, computing in memory and RowHammer all grow out of it.

## Large memories are slow

A longer bit line has more cells on it, so it has more capacitance, and each cell needs
longer to move it. The cure is to cut the memory into many small arrays, each with its
own decoder and amplifiers. But these take area and store nothing. So a designer must
choose:

| | Short lines, many small arrays | Long lines, few large arrays |
|---|---|---|
| Speed | fast | slow |
| Area that stores bits | small part | large part |
| Cost of a bit | high | low |

There is a second reason. A signal must *travel* to the array and back, and a memory of
twice the capacity covers twice the area. **Large, fast and cheap: no memory is all
three.** This is geometry, and no technology escapes it.

## The way out: a hierarchy

Computers therefore have several memories, each larger and slower than the one before:

| Level | Usual size | Time to read | Made of |
|---|---:|---:|---|
| registers | 1 KB | under 1 ns | flip-flops or small arrays |
| first cache | 32 to 128 KB | about 1 ns | SRAM |
| last cache | 10 to 100 MB | 10 to 20 ns | SRAM |
| main memory | 10 to 1000 GB | 50 to 100 ns | DRAM |
| drive | 1 TB and more | 50 to 100 µs | flash |

(Orders of magnitude.) It works because programs are creatures of habit. What was used
just now will probably be used again soon (**locality in time**). So will its neighbours
(**locality in space**). A **cache** keeps recent data close by, in blocks of 64 bytes
or so. If 95% of the reads find their data in a cache of 1 ns, and the others wait for
80 ns, the average is

```text
0.95 × 1 + 0.05 × 80 = 5 ns
```

Four of these five nanoseconds come from the rare misses. That is why the slowest level
deserves our attention most. The gap has been called the **memory wall**
[[Wul95]](bibliography.md#wul95).

The next chapters take the two kinds of cell in turn: [SRAM](sram.md), which fills the
caches, and [DRAM](dram-cell.md), which fills the main memory.

## Check yourself

<details>
<summary>A memory has 4096 words of 32 bits, and its array has 512 rows. How many columns? How is the address split?</summary>

4096 × 32 = 131,072 bits, and divided by 512 rows this gives 256 columns. A row holds 8
words. The address has 12 bits: 9 choose the row, and 3 choose one of its 8 words.

</details>

<details>
<summary>Why must only one word line be on at a time?</summary>

All cells of a column share one bit line. If two rows were connected, two cells would
drive the same wire, and might disagree. ([Later](logic-in-memory.md) we shall do
exactly this, on purpose.)

</details>

<details>
<summary>The hit rate of the cache falls from 95% to 90%. What happens to the average time?</summary>

It becomes 0.9 × 1 + 0.1 × 80 = 8.9 ns, nearly twice as long. A small change in the hit
rate is a large change in the speed.

</details>

**Read more:** [[HH]](bibliography.md#hh), chapters 5 and 8; Onur Mutlu's lectures on
memory organization, with slides and videos [[MutD]](bibliography.md#mutd).
