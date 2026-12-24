# SRAM: a ring that remembers

The memory of caches and register files is **SRAM**, static random-access memory. It is
made of the same transistors as the logic around it. How do we make a gate *remember*?

## A ring that agrees with itself

Take an inverter, and feed its output to a second one. The second gives back the value
that we started with. So connect it to the first input, and take the source away:

```text
Q = 0  ->  first inverter  ->  QB = 1  ->  second inverter  ->  Q = 0   ... for ever
Q = 1  ->  first inverter  ->  QB = 0  ->  second inverter  ->  Q = 1   ... for ever
```

There are two states, and each keeps itself up. If noise lifts a 0 a little, the
inverters push it back down. That is what "static" means. The bit stays for as long as
there is power, and nobody has to look after it.

Imagine a ball in a landscape with two valleys and a hill between them. Storing means
lying in a valley. Writing means pushing the ball over the hill. Reading means looking
where it lies, *without* pushing it over. Every memory in this book is such a landscape,
and nearly every fault of a memory is a ball on the wrong side.

## The cell

Two inverters have four transistors. Two more connect the ring to the bit lines, when
the word line is on:

<figure>
{{#include figures/sram-cell.svg}}
<figcaption>The SRAM cell with six transistors. BLB carries the opposite of BL.</figcaption>
</figure>

**To write**, drive the bit lines hard, one to 1 and the other to 0, and switch the word
line on. The drivers at the end of the column are strong, the inverters in the cell are
weak, and the ring gives way.

**To read**, nobody drives:

1. Charge both bit lines to 1, and let go. This is the **precharge**.
2. Switch the word line on. One side of the cell holds a 0, and its transistor begins to
   pull its bit line down.
3. The cell is small and the line long, so this is slow. Do not wait for the end. After
   a tenth of a volt, the **sense amplifier** compares the two lines and decides.

Two lines are better than one here. Noise mostly hits both alike, and only the
*difference* counts.

## The cell must be strong and weak at once

Look at a read again, at the side that holds a 0. The bit line is at 1, and through the
access transistor it pulls the 0 *up*. If it wins, the ball rolls over the hill: *the
read has destroyed the bit.* During a write, we want exactly that to happen.

| Must win | against | when |
|---|---|---|
| the inverter's transistor to ground | the access transistor | reading |
| the access transistor | the inverter's transistor to the supply | writing |

So the three are given different strengths, in this order: to ground the strongest,
access in the middle, to the supply the weakest. The distance that remains to a flip is
called the **static noise margin** [[See87]](bibliography.md#see87).

Now count. A cache of 10 MB has 80 million cells, and no two transistors are quite
alike: a few atoms more or less make a difference. The deviations follow the bell curve,
whose width is called sigma:

| A cell fails if it is off by | Failing cells in 10 MB |
|---|---:|
| 3 sigma | 108,000 |
| 4 sigma | 2,500 |
| 5 sigma | 23 |
| 6 sigma | 0.08 |

What would be excellent for a gate is hopeless here. **A memory is judged by its worst
cell**, out of millions. This is why SRAM shrinks more slowly than logic, why it is the
first to fail when the voltage is lowered, and why arrays are built with a few spare
rows and columns to replace the bad ones. Remember this too. We shall meet the worst
cell again.

## Ports

One word line and one pair of bit lines allow one access at a time. This is one
**port**. A processor that reads two registers and writes a third *in the same cycle*
needs three. Each further port adds a word line, one or two bit lines and more
transistors to *every cell*. The cell grows in width and in height, so its area grows
about with the square of the number of ports.

And it opens a question. What if one port reads the very word that another one is
writing? The cell is being pushed over the hill at that moment. The answer depends on
the design, so it must be [stated](sequential.md#memories), not guessed.

## What it costs

Six transistors for a bit, with two word line contacts and two bit lines, take a lot of
room: about 0.02 µm² in a 5 nm process. All cells leak all the time, used or not. For 10
MB this is fine. For 16 GB, the cells alone would need nearly 30 cm² of silicon, more
than three of the largest chips that can be made.

For main memory we need a cell with *one* transistor.

## Check yourself

<details>
<summary>Why are the bit lines precharged to 1 and not to 0?</summary>

NMOS transistors pull down strongly but pull up weakly, and the access transistors are
NMOS. Starting at 1, the cell has to do only what it does well.

</details>

<details>
<summary>In a read, the word line is on for all columns, but we want only one word. What happens to the other cells?</summary>

They are read as well. Each pulls its bit line down, which costs energy, and each passes
through the critical moment described above. The multiplexer drops their values.

</details>

<details>
<summary>Spare rows can repair 20 bad cells. Is a cell that fails at 5 sigma good enough for 10 MB?</summary>

Not quite. On average 23 cells are bad, so more than half of the chips could not be
repaired.

</details>

**Read more:** [[WH]](bibliography.md#wh), the chapter on array subsystems;
[[See87]](bibliography.md#see87).
