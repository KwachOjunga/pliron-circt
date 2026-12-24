# Silicon

Silicon is the material that all others are measured against, so it comes first. It is
not the best semiconductor in any column of [the table](figures-of-merit.md#the-table).
This chapter asks why it is still the answer for nearly all logic, how it has been
changed to stay so, and what each change means for a synthesis tool.

## Why silicon

Reasoning from the previous part:

- **The oxide.** Heat makes a nearly perfect insulator with nearly no traps. Today's
  gate insulator is mostly hafnium oxide, but a layer of silicon dioxide a few atoms
  thick still sits below it, to keep the boundary clean.
- **Two usable carriers.** Holes are three times slower than electrons, not a hundred
  times. CMOS works.
- **A gap that is just right.** 1.12 eV gives a good off state up to about 150 °C, and
  still allows supplies well under 1 V.
- **A crystal without dislocations,** 300 mm wide, from an element that makes up more
  than a quarter of the earth's crust.
- **Sixty years of learning.** A factory for the leading process costs tens of billions
  of dollars. A rival has to beat not silicon, but silicon plus that.

And its weaknesses follow just as directly: no light (indirect gap), poor at high
voltage (field), and lost above about 200 °C (carriers made by heat).

## Bulk and SOI

In an ordinary **bulk** wafer, the transistors sit in the same crystal that forms the
whole wafer. Their source and drain have a capacitance to it, and a leakage through it.

**Silicon on insulator** (SOI) puts a thin film of silicon on a buried layer of oxide
[[CC03]](bibliography.md#cc03). From first principles:

- less capacitance below source and drain, so the same speed for less energy;
- in a very thin film (FD-SOI, *fully depleted*), no path for leakage deep below the
  gate;
- the wafer under the oxide works as a second gate. A voltage on it shifts the threshold
  of whole blocks *while the chip runs*: fast when needed, and tight when idle;
- a particle from space makes a track of charge, but only the part in the thin film
  counts. SOI is popular in space.

The price is the wafer, and heat: silicon dioxide conducts heat a hundred times worse
than silicon.

> **For synthesis:** a movable threshold is one more corner, or one more mode, in timing
> analysis. The tool needs a library for each setting of the back voltage.

## Strain: a better material without changing it

Stretch a silicon crystal by 1%, and its bands shift. Electrons gather in the valleys in
which their mass in the direction of motion is small, and collide less. For holes,
squeezing helps. So:

- p-channel transistors get a source and drain of **silicon-germanium**, whose larger
  atoms squeeze the channel between them;
- n-channel transistors get a film that stretches them.

In production since about 2003, this raised the hole mobility so much that p- and
n-channel transistors became nearly equal in recent processes. Lee and others review the
physics [[Lee05]](bibliography.md#lee05).

> **For synthesis:** this quietly changes which gates are cheap. If the holes are as
> good as the electrons, NOR is no longer much worse than NAND. A mapper does not need
> to know why. It reads it in the [Liberty file](netlist.md#liberty-the-catalogue). This
> is what a library is *for*.

## Fins, then sheets

The [last part](transistors.md#short-channels-and-new-shapes) gave the reason: the gate
must surround a thin channel. **FinFETs** came into production in 2011, and
**nanosheets** around 2022. TSMC's nanosheet process N2 was reported in [volume
production in late
2025](https://www.tomshardware.com/tech-industry/semiconductors/leading-edge-foundry-roadmaps-for-tsmc-intel-and-samsung-outlining-the-path-to-1-4nm-nodes-and-beyond),
and Intel's 18A combines nanosheets with power delivery from the back.

The next step in research and development is to stack the p-channel transistor on top of
the n-channel one, the **complementary FET**, so that an inverter takes the area of a
single transistor.

### What "2 nm" means

Nothing in a 2 nm process measures 2 nm. The gates are more than ten nanometres long,
and the closest metal lines are over 20 nm apart from centre to centre. Until the 1990s
the name was the length of the gate. Now it is the name of a generation. Compare
processes by transistors per area, by speed at a given power, and by price.

## Wires, and power from behind

As [we computed](electronics.md#why-a-gate-takes-time), a thin wire is hundreds of times
slower than a thick one. In recent generations the transistors improved faster than the
wires, and so:

- Placement and routing decide the speed. Synthesis without a model of the wires
  optimizes the wrong thing. Modern flows therefore place cells roughly *during*
  synthesis.
- Power used to come down through all the layers of signal wiring. **Backside power
  delivery** thins the wafer, and brings the power in from below, straight to the
  transistors. The front is left for signals. The supply loses less voltage on the way,
  and the cells can be packed closer.
- Ruthenium and molybdenum replace copper or tungsten in the thinnest wires. They are
  worse in bulk, but need less lining, and their electrons collide so often anyway that
  the walls matter less.

## Cold silicon

At 77 K, the temperature of liquid nitrogen, the swing falls towards 15 mV, the mobility
rises, and copper conducts several times better. The same work can be done at a much
lower voltage. In practice the cooler takes some ten watts for each watt that it removes
at that temperature, so the gain must be larger than that. The energy goes with V². It
is a serious candidate for data centres.

## One chip, many libraries

For the same process, a factory offers a choice that a synthesis tool must make for each
cell:

| Choice | Trades |
|---|---|
| Threshold (three to five kinds) | speed against leakage |
| Height of the cells | speed against area |
| Drive strength | delay against area and input load |
| Number of fins or width of the sheets | the same, in steps |

A typical strategy: map everything with slow, tight cells, find the paths that are too
slow, and swap only their cells for fast, leaky ones. The function does not change, and
often not even the position. In this way, one netlist of logic becomes thousands of
possible circuits.

SKY130, which [pliron-circt uses](netlist.md), is a process from around 2001: planar
transistors, aluminium wires, 1.8 V. It lacks nearly everything in this chapter, and
that makes it the ideal place to learn. The gates still dominate the wires, the rules
are few, and everything is public.

## How far can it go?

A sheet of silicon thinner than about 3 to 4 nm loses its mobility, because its
electrons scatter on every unevenness of the two surfaces. By the rule that length is a
multiple of thickness, that puts the end of the gate's shrinking near 10 nanometres.
After that, there are three ways on: stack (more layers), specialize
([accelerators](accelerators.md) of all kinds), or change the material. The next
chapters are about the third.

## Check yourself

<details>
<summary>Why is silicon dioxide still there, when the main insulator is hafnium oxide?</summary>

Hafnium oxide placed directly on silicon leaves many open bonds, which are traps. The
thin oxide provides the clean boundary, and the hafnium oxide the capacitance without
tunnelling.

</details>

<details>
<summary>A tool swaps a cell for one with a lower threshold. Which checks of the flow must run again?</summary>

Timing (it is faster, so hold times may now fail) and power. Not the proof of
equivalence in principle, since the function is the same. A careful flow runs it anyway,
as it is cheap.

</details>

**Read more:** [[WH]](bibliography.md#wh); [[His00]](bibliography.md#his00) and
[[Lou17]](bibliography.md#lou17) for the two changes of shape.
