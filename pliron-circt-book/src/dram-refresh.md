# Memory forgets

The D in DRAM stands for *dynamic*, a polite word for *forgetful*. The bucket leaks.
This chapter asks how fast, what it costs to keep it filled, and what else can change a
bit.

## Where does the charge go?

A closed tap still drips. We know the paths from [the transistor](transistors.md):

- **Under the gate.** Below the threshold the current does not stop. It falls by a
  factor of ten for each [60 to 100 mV](transistors.md#the-60-millivolt-wall).
- **Through the junction.** The cell ends in a p–n junction, biased backwards. [Heat
  tears a few electrons loose](solids.md#heat-and-why-the-gap-is-in-an-exponent) there,
  and the field sweeps them into the cell. A crystal defect in the wrong place acts as a
  stepping stone, and makes this many times worse.
- **Next to the gate**, where a strong field pulls electrons across the gap.

We have [20,000 electrons](dram-cell.md#how-much-may-be-lost) to lose. The rule of the
standard is that each cell must last **64 ms**. So the worst cell that may be sold leaks

```text
20,000 electrons / 64 ms = 320,000 per second = 0.05 pA
```

That is one electron every 3 µs. No current in any other part of a computer is watched
so closely.

## Refresh

The cure is simple. [Reading a row restores
it](dram-cell.md#reading-a-cup-poured-into-a-bathtub). So open and close each row in
time. The controller sends 8192 REFRESH commands in 64 ms, one every 7.8 µs, and for
each the chip opens the next group of rows by itself.

It costs time. In a chip of 8 Gb, each command blocks the rank for about 350 ns:

```text
350 ns / 7.8 µs = 4.5% of the time
```

It costs energy as well, even when the computer does nothing. That is why a sleeping
laptop runs its battery down. And it grows: a chip with twice as many rows has twice as
much to refresh in the same 64 ms.

## Not all cells are equal

Must it be so often? Liu and others looked at the distribution. In 32 GB, that is more
than 10¹¹ cells, *fewer than 1000* need to be refreshed more often than every 256 ms
[[Liu12]](bibliography.md#liu12). All others are refreshed too often, for the sake of a
few. Here is the [worst cell](sram.md#the-cell-must-be-strong-and-weak-at-once) again.

So their proposal, **RAIDR**, measures the rows, notes the few weak ones, and refreshes
the others less often. That sounds easy. Then the same group measured real chips and
found out why it is not [[Liu13]](bibliography.md#liu13):

- **It depends on the neighbours.** Bit lines run side by side, and disturb each other
  while they are read. So a cell may last with one pattern of data around it, and fail
  with another. This is **data pattern dependence**.
- **It changes with time.** Some cells hold for seconds, then suddenly for much less,
  and later for long again. A single defect traps an electron and lets it go at random.
  This is **variable retention time**. A test today says little about tomorrow.
- **It depends on heat.** In their worst case, 10 °C more cost 46.5% of the time. Above
  85 °C, chips must be refreshed twice as often.

Conversely, cold helps very much. A module that is cooled with a spray and pulled out
keeps much of its content for a while, long enough to read secret keys from it
[[Hal09]](bibliography.md#hal09).

## Other ways to lose a bit

- **Particles.** A neutron from cosmic rays, or an alpha particle from the package,
  leaves a trail of loose electrons in the silicon. In a small cell, 20,000 are enough.
  This is a **soft error**: the bit is wrong, but the cell is healthy.
- **Broken cells**, wires and pins, from the start or with age.
- **Transfer errors** on the fast wires of the channel.
- **The neighbours.** That deserves [a chapter of its own](rowhammer.md).

## Repairing: error-correcting codes

Add a few bits to each word, so chosen that a single wrong bit can be *found*. How? Give
each position in the word a number. Let each check bit be the [XOR](bits-and-gates.md)
of all positions that have a 1 at a certain place of their number. After reading,
compute the check bits again and compare. The places that differ, read as a binary
number, *are* the position of the wrong bit. Flip it back.

For 64 bits of data, 8 check bits correct one error and detect two. This is **SECDED**.
It explains the ninth chip on a module for servers, or here the two extra ones on [our
photograph](dram-system.md#the-ladder). And note its nature: the check is a tree of
XORs, and thus an ordinary task for [synthesis](synth.md).

A code has a limit, though. Three wrong bits in one word may pass unnoticed, or may even
be "corrected" into a fourth. It was made for *rare* and *independent* faults. Hold on
to these two words. In the next chapter somebody causes faults on purpose.

## Check yourself

<details>
<summary>Is refresh needed for a row that a program reads every 10 ms?</summary>

No, each reading restores it. But the chip does not keep a record of it, so it is
refreshed all the same.

</details>

<details>
<summary>Cells become smaller, and hold half the charge. What must happen to their leakage?</summary>

It must halve too, or the 64 ms cannot be kept. This is one of the reasons why DRAM
shrinks so slowly today.

</details>

<details>
<summary>A test writes all 1s, waits 64 ms, and finds no error. Are all cells good?</summary>

No. The cells whose *empty* state would be disturbed were not tested, other patterns of
data may be worse, some cells change with time, and it may get warmer.

</details>

**Read more:** [[Liu12]](bibliography.md#liu12), [[Liu13]](bibliography.md#liu13);
[[MutC]](bibliography.md#mutc), the lectures on data retention.
