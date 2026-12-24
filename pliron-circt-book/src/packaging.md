# The other substrate: packages and stacks

In a chip factory, *substrate* means the wafer. In the building next door, it means the
board that the chip is mounted on. That one now matters as much. Many large "chips" are
a dozen pieces of silicon on a common floor.

## Why cut a chip into pieces?

1. **Yield.** By our [formula](crystals.md#yield-or-why-size-is-money), with 0.1 defects
   per cm², a chip of 8 cm² works 45% of the time, and one of 1 cm² 90%. Test the small
   ones, and join only good ones.
2. **The mask limit.** A lithography machine exposes at most 26 × 33 mm at a time. A
   single chip cannot be larger than about 8.6 cm².
3. **Each part in its best process.** Logic gains from the newest one. Static memory has
   nearly stopped shrinking, and circuits for inputs and outputs do not shrink at all.
   Put those in an older, cheaper process, or in GaN or indium phosphide.

The price is that a signal must leave the chip. The whole field is about making that
less bad.

## The unit of account: energy and density at the edge

| Path | Distance between contacts | Energy per bit, order of magnitude |
|---|---|---|
| A wire on the chip, 1 mm | under 0.1 µm | 0.1 pJ |
| Chip on chip, copper bonded to copper | 1 to 10 µm | below 0.1 pJ |
| Side by side on silicon | 25 to 55 µm | 0.2 to 0.5 pJ |
| Side by side on an ordinary substrate | 100 to 130 µm | 0.5 to 2 pJ |
| Over a circuit board | 500 µm and more | 5 to 10 pJ |

These follow from C × V² and from the number of wires. **Many slow wires beat a few fast
ones**, if you have room for them. A fast wire needs circuits to sharpen, align and
recover the signal. This is the reason behind **HBM**, *high bandwidth memory*: a stack
of DRAM chips next to the processor. HBM4 has 2048 data wires for each stack. At 8 Gb/s
each:

```text
2048 × 8 Gb/s / 8 = 2 terabytes per second, from one stack
```

No circuit board could carry 2048 such wires. So the floor must be fine enough to draw
them.

## Materials for the floor

| Material | Finest wires | Expands with heat | Notes |
|---|---|---|---|
| Organic laminate (resin and glass fibre) | about 5 to 10 µm | 5 times silicon or more | cheap, large, warps |
| Silicon interposer | under 1 µm | equals silicon | made in a chip factory, costly, limited in size |
| Silicon bridges in an organic floor | fine only where needed | mixed | a good compromise |
| Glass core | about 2 µm | *can be chosen* | flat, stiff, brittle |
| Ceramic | coarse | close to silicon | robust, conducts heat |
| Silicon carbide, diamond | – | close to silicon | for spreading heat |

Why does expansion matter so much? Take a package of 80 mm that warms by 80 °C. The
organic floor grows by about 15 parts per million for each degree, silicon by 2.6. From
the centre to the edge, 40 mm, the difference is

```text
40 mm × 80 × (15 − 2.6) × 10⁻⁶ ≈ 0.04 mm = 40 µm
```

as much as a whole solder ball in a fine package. The balls shear and crack. So the
floor for a large package needs to be stiff and to grow at the same rate as silicon.
**Glass** can be mixed to do so. It is also flat enough for fine lithography, and loses
little at high frequencies. But it cracks, and in August 2026 it was [still being
qualified](https://www.tomshardware.com/tech-industry/manufacturing/glass-substrate-roadmap-examined),
after several delays.

## Upwards

Stacking shortens wires more than anything. A block of 10 × 10 mm becomes two of 7 × 7
mm, and the longest path falls by about 30% *in every direction*.

- **Through-silicon vias** are copper posts through a thinned chip. HBM uses thousands.
- **Hybrid bonding** presses two polished wafers together, so that oxide joins to oxide
  and copper to copper, with contacts a few micrometres apart or less.
- **Monolithic 3D** grows a second layer of transistors on top of the first. The lower
  ones survive only about 400 °C, which rules out silicon crystals grown in place. This
  is where [IGZO](thin-film.md) and [layered materials](thin-materials.md) come in.

The limit is heat. Two active layers make twice the heat on the same area, and the lower
one has to send its share through the upper one. So one puts memory on top of logic
(little heat above, much below) or the other way round, with the hot part next to the
cooler. No one yet stacks two layers of fast logic without giving up speed.

> **For synthesis:** a new first step appears: **partitioning**. Cut the netlist into
> pieces so that few signals cross, and each piece fits. It is an old problem
> [[KLMH]](bibliography.md#klmh) with new weights, since a crossing now costs a known
> energy and delay. A compiler with hierarchy, in which a [module](hw.md) stays a
> module, has a natural place to cut. One that dissolves everything into ANDs at once
> has none.

## Check yourself

<details>
<summary>Four chips of 2 cm² replace one of 8 cm². With D = 0.1, how much silicon is wasted in each case?</summary>

A chip of 2 cm² yields exp(−0.2) = 82%, so 18% of the silicon is lost. The large one
loses 55%.

</details>

<details>
<summary>Why not run the 2048 wires of HBM at four times the speed, with 512 wires?</summary>

One could, and ordinary graphics memory does something like that. But the energy for
each bit rises, as the signal must be equalized, and the clock recovered. The heat would
sit right beside the processor.

</details>

**Read more:** [[KLMH]](bibliography.md#klmh) on partitioning;
[[WH]](bibliography.md#wh) on packages and power.
