# How a bit is kept

Memory takes most of the area of a modern chip, and moving data to and from it most of
the energy. Before we compute *in* memory, we must know how a memory cell works, from
the physics up.

## What a memory needs

Two states, a hill between them, a way to push the system over the hill (write), and a
way to see on which side it is (read). Everything follows from the height of the hill:

- To keep a bit for ten years against the random kicks of heat, the hill has to be about
  **40 to 60 times k × T** high, or more than 1 eV.
- The higher the hill, the more it takes to write.

Fast to write and kept for ever pull in opposite directions. There is no perfect memory.
There are only positions on this line.

## Memories that hold charge

**SRAM.** Two inverters in a ring hold each other: one's output is the other's input.
Two more transistors connect the ring to a pair of **bit lines**, when the **word line**
is on. Six transistors. It needs power, but it is as fast as logic and made in the same
process.

**DRAM.** One transistor and one capacitor of about 10 fF. Charge leaks away, so each
cell is read and rewritten every 64 ms or so. How is it read? The capacitor is connected
to a long bit line with, say, 80 fF, which was set to half the supply. The charge
spreads out:

```text
change = 0.55 V × 10 / (10 + 80) = 61 mV
```

A **sense amplifier** at the end of each line tips over to 0 or 1 from this small
difference, and thereby writes the full value back. Remember two things. *A read opens
an entire row, some 8000 cells or more, at once.* And *the value appears by charges
mixing on a wire*. Mixing is a kind of arithmetic.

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

## The wall

Collect what we know about distances:

| Read | Energy |
|---|---:|
| 8-bit addition | 0.03 pJ |
| 64 bits from a small SRAM | 10 pJ |
| 64 bits from a large SRAM | 100 pJ |
| 64 bits from DRAM | over 1000 pJ |

(45 nm, from [[Hor14]](bibliography.md#hor14).) Now look *inside* a DRAM chip. A row of
8192 bits appears at the sense amplifiers at once, in every bank. Then 64 or so go out
through the pins. **The memory has a hundred or a thousand times more bandwidth inside
than outside.** A processor waits at the door of a full warehouse.

There are two answers. *Processing near memory* puts small processors behind the door,
next to the banks. *Processing in memory* lets the cells and sense amplifiers do the
work. Mutlu and others explain both [[Mut19]](bibliography.md#mut19).

## Check yourself

<details>
<summary>Why must DRAM write a row back after reading it?</summary>

Reading connects the small capacitor to the large bit line, which spoils its charge. The
sense amplifier recovers the value and restores the full charge.

</details>

<details>
<summary>A cache is written 10⁹ times per second. Could it be made of RRAM?</summary>

A cell that is hit all the time would wear out in a second or less. Even spread over a
million cells, it would take days at most. MRAM comes closer.

</details>

**Read more:** [[IW18]](bibliography.md#iw18); [[Mut19]](bibliography.md#mut19);
[[WH]](bibliography.md#wh) on SRAM.
