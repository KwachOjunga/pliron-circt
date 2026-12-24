# Other ways to keep a bit

SRAM keeps a bit in a ring, DRAM in a bucket. There are more ways. This chapter lists
them, and asks why none has replaced the two.

## What every memory needs

Two states, a hill between them, a way to push the system over the hill (write), and a
way to see on which side it is (read). Much follows from the height of the hill:

- To keep a bit for ten years against the random kicks of heat, the hill has to be about
  **40 to 60 times k × T** high, or more than 1 eV.
- The higher the hill, the more it takes to write.

Fast to write and kept for ever pull in opposite directions. There is no perfect memory.
There are only positions on this line. DRAM stands at one end. Its hill is so leaky that
we must [push the ball back up](dram-refresh.md#refresh) sixteen times a second.

## Other memories that hold charge

**Flash.** A transistor with charge trapped inside its insulator. The trapped electrons
shift the threshold. The hill is several electronvolts high, so the bit stays for years.
Writing forces electrons through the oxide with 15 to 20 V. That is slow, and wears it
out after some thousands of cycles. With eight, or sixteen, different amounts of charge,
one cell holds three or four bits. It is stacked in hundreds of layers.

**Gain cells.** Two or three transistors: charge sits on the gate of one, and its
current is read. The read does not destroy the bit. With [IGZO](thin-film.md), which
hardly leaks, the bit lasts from seconds to hours, and the cell can be put above the
logic.

## Memories that change a resistance

The next group stores no charge. The *material* changes, and with it the resistance. To
read, apply a small voltage and measure the current.

| Kind | What moves | How | Writes before it wears out |
|---|---|---|---|
| **RRAM** | oxygen gaps in an oxide | a voltage builds or breaks a thin conducting thread | 10⁶ to 10⁹ |
| **PCM** [[Bur10]](bibliography.md#bur10) | the order of the atoms | heat: slow cooling gives a crystal (conducts), fast cooling a glass (does not) | 10⁸ or so |
| **MRAM** [[Apa16]](bibliography.md#apa16) | the direction of a magnet | a current of aligned spins turns it | 10¹² or more |
| **FeFET** | dipoles in [hafnium oxide](new-switches.md#let-the-gate-help-ferroelectrics) | a voltage on the gate | 10⁵ to 10¹⁰ |

(Orders of magnitude. They vary much between laboratories and products.)

All four keep the bit without power, and are placed between the metal layers above the
transistors. MRAM's two resistances differ only by a factor of 2 to 3, and those of the
others by 10 to 1000 or more. MRAM and RRAM are offered today in place of flash in chips
where flash can no longer be made.

### The memristor

In 1971 Leon Chua argued from symmetry. There are four basic quantities (charge,
current, voltage, flux). Resistors, capacitors and coils link three of the pairs, so a
fourth element should exist: a resistor whose resistance depends on the charge that has
passed through it [[Chu71]](bibliography.md#chu71). In 2008 a team at Hewlett-Packard
connected this idea to its titanium oxide devices [[Str08]](bibliography.md#str08).
Whether these are Chua's element in the strict sense is still debated. The name
**memristor** is now used for the whole table above.

## The crossbar

The densest arrangement is a grid: word lines one way, bit lines the other, and one cell
at each crossing. The area is 4 F², F being the narrowest line that can be drawn. With
resistive cells no transistor is needed at all, in theory. In practice, current sneaks
round through neighbouring cells. So each needs a **selector**, or a transistor.

## Why DRAM is still there

| | Read | Write | Kept without power | Wears out |
|---|---|---|---|---|
| SRAM | fast | fast | no | no |
| DRAM | medium | medium | no | no |
| Flash | slow | very slow | years | after thousands of writes |
| Resistive kinds | medium | medium to slow | years | see above |

A main memory must be cheap *and* take 10¹⁵ writes without complaint. Only DRAM does
both today. Intel sold a main memory of the resistive kind (Optane) from 2019, and gave
it up a few years later. The other kinds have found places of their own, where a bit
must survive without power, or where the cell itself shall
[compute](logic-in-memory.md).

## Check yourself

<details>
<summary>A cache is written 10⁹ times per second. Could it be made of RRAM?</summary>

A cell that is hit all the time would wear out in a second or less. Even spread over a
million cells, it would take days at most. MRAM comes closer.

</details>

<details>
<summary>Would resistive memories be safe from RowHammer?</summary>

From this one, since they do not hold charge. But their cells are close neighbours too,
and are switched with heat or strong fields. Each new cell has to be tested for the
disturbances of its own kind.

</details>

**Read more:** [[IW18]](bibliography.md#iw18); [[Bur10]](bibliography.md#bur10);
[[Apa16]](bibliography.md#apa16).
