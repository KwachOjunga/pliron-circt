# Computing with currents

The last chapter used memory cells as switches. A resistive cell can do more. Its
conductance is a *number*. This opens a different way to compute, which has no logic
gates in it, and which logic synthesis nevertheless has to serve.

## A matrix in one step

Two laws of electricity are enough:

- **Ohm:** current = voltage × conductance. That is a *multiplication*.
- **Kirchhoff:** currents that meet on a wire add up. That is a *sum*.

Store a matrix as conductances in a [crossbar](memory.md#the-crossbar). Put a list of
voltages on the rows. The current of each column is one element of the product:

<figure>
{{#include figures/crossbar.svg}}
<figcaption>A crossbar computes a matrix times a vector. Each black box is a cell with a stored conductance G.</figcaption>
</figure>

A grid of 256 × 256 does 65,536 multiplications and additions in one step, in the area
of the memory itself. *And the weights never move.* The [systolic
array](accelerators.md#the-systolic-array) does as many in a cycle, with 65,536
multipliers. For neural networks, in which the same weights are used again and again, it
looks perfect.

## Follow the numbers

As before, do the whole account. Weights and inputs shall have 8 bits.

**Weights.** One cell holds perhaps 2 bits reliably. So a weight takes four cells, in
four columns. Negative weights need a second set, or an offset.

**Inputs.** An accurate voltage of 8 bits is expensive. So one sends one bit at a time,
in eight steps, as 0 or a fixed voltage.

**Outputs.** With 128 rows, and cells from 0 to 3, a column's sum lies between 0
and 384. To tell all of these apart takes a converter from analog to digital of **9 bits**.

**The converter.** That is where the energy goes. A good one of 9 bits takes about 2 pJ
for each conversion. We need 8 steps × 4 columns = 32 conversions for 128 products:

```text
32 × 2 pJ / 128 = 0.5 pJ for each 8-bit multiplication
```

A digital 8-bit multiplier takes 0.2 pJ, even in the old 45 nm process. **So the analog
array does not win in arithmetic.** It wins, if it does, because reading the weights
from a memory would have cost more than either.

This calculation is the heart of the matter, and it explains the research: ISAAC
[[Sha16]](bibliography.md#sha16) saves one bit in the converter by storing some columns
inverted when their sum would be large, and shares the converters. Others let the sum be
inexact, and train the network to bear it.

## Noise and other company

Every fault of the device is now a fault in the *result*, not hidden by a threshold as
in digital logic:

- **Programming is inexact.** Write, measure, correct, repeat.
- **Drift.** The conductance of phase-change cells falls with time, by a known law, so
  one can correct the average.
- **Wires have resistance.** Cells far from the driver see less voltage. This limits the
  size to some hundreds of rows.
- **Temperature** changes everything by a little.

The result is worth some 4 to 8 bits. Neural networks can live with that. A bank account
cannot. In 2022, Wan and others reported a chip with RRAM that kept an accuracy
comparable to software with 4-bit weights on several tasks
[[Wan22]](bibliography.md#wan22). Sebastian and others review the devices and their uses
[[Seb20]](bibliography.md#seb20).

A middle way has many friends in industry: arrays of **SRAM** cells that multiply bit by
bit, and add the results with *digital* adder trees placed right beside the cells. There
is no converter and no noise, and it shrinks along with logic.

## What is left for logic synthesis?

More than you may think. Around each array there is digital logic: to feed the bits, to
shift and add the eight steps and four columns, to correct offsets, to compute the
non-linear function, to send results on. In many chips it takes most of the area. It is
ordinary RTL, and it goes through an ordinary flow. Only two things are new.

**The array is a black box with a contract.** For the digital part it is an [external
module](hw.md) with a known latency. Its function is known only *approximately*.
Equivalence can be proved up to its pins, and not through it. What one can check there
is a bound on the error, and that is a question for statistics.

**Time and accuracy can be exchanged.** Fewer bits per step mean cheaper converters and
more steps. This is again [scheduling](accelerators.md#from-an-algorithm-to-a-circuit),
with one more quantity to trade.

## Digital or analog?

| | Digital | Analog |
|---|---|---|
| A small error | is removed at every gate | stays, and adds up |
| One more bit of accuracy | a little more logic | up to four times the energy |
| Can be composed without limit | yes | no |
| Can be proved | yes | only bounded |
| Best at | everything exact | large sums of rough products |

The first line is the reason why this book exists. Digital logic pays for restoring its
levels at each gate, and gets in return the right to be composed, optimized, transformed
and proved, by programs such as this one.

## Check yourself

<details>
<summary>What converter does a column of 64 cells with 1 bit each need?</summary>

The sum is 0 to 64, which is 65 values: 7 bits. (For 0 to 63, 6 would do. This is why
people like to drop one row, or to use a trick such as ISAAC's.)

</details>

<details>
<summary>Why does an extra bit cost up to four times the energy in analog circuits?</summary>

A bit more means half the error. Random noise falls with the square root of the energy
or the time spent. Halving it takes four times as much.

</details>

**Read more:** [[Seb20]](bibliography.md#seb20); [[Sha16]](bibliography.md#sha16);
[[Wan22]](bibliography.md#wan22).
