# Gallium arsenide, indium phosphide and their family

Take one element with three outer electrons (aluminium, gallium, indium) and one with
five (phosphorus, arsenic, antimony). Together they have eight, as two silicon atoms do.
There are nine such pairs, and they mix. **You can compose a semiconductor to order**:
choose a gap, then choose the lattice spacing so that it fits a wafer you can buy.

## What the family is good at

**Light electrons.** In gallium arsenide, GaAs, the effective mass is 0.06 of a free
electron's, and the mobility 8500. In indium gallium arsenide with 53% indium, which
fits exactly on indium phosphide, it is about 12,000.

**A direct gap.** They shine. Every laser that feeds an optical fibre is made of this
family.

**Heterojunctions without mismatch.** GaAs and aluminium arsenide have nearly the same
spacing, to about 0.1%. So layers can be stacked at will, with perfect boundaries. The
[HEMT](transistors.md#a-junction-between-two-materials) was born here
[[Mim80]](bibliography.md#mim80).

**Insulating wafers.** Pure GaAs hardly conducts, so wires on it lose little at radio
frequencies.

| Job | Material |
|---|---|
| Transmitter of a phone | GaAs bipolar transistors |
| Fastest transistors, over 1 THz | indium phosphide with InGaAs |
| Lasers at 1310 and 1550 nm for fibre | indium phosphide |
| Red LEDs, lasers of printers and face scanners | GaAs family |
| Solar cells of satellites | several junctions, each for a part of the spectrum |

## The computer that was almost made of it

In the 1980s it looked obvious. Electrons six times faster must mean faster computers.
The Cray-3, designed around GaAs chips, was finished in the early 1990s. Its company
went bankrupt in 1995. "Gallium arsenide is the technology of the future, and always
will be", said the engineers.

Go through the reasons with [our list](transistors.md#what-a-logic-switch-must-do), as
they apply to every new material:

1. **No oxide.** GaAs oxides are full of traps, which hold the surface at a fixed
   voltage whatever the gate does. So the gate had to be metal directly on the
   semiconductor, which is a diode, and the logic could swing only by some 0.6 V.
2. **No good holes.** 400 against 8500. So no CMOS, but [direct-coupled
   logic](gan-logic.md#way-1-only-electrons), which burns power at rest.
3. **Few places for electrons.** There is a price for a small mass: fewer states per
   unit of energy. It is hard to fit many electrons into the channel. Current is charge
   × speed, and in a very short transistor the small charge eats up much of the gain in
   speed.
4. **Fragile, small, expensive wafers**, and poor heat conduction.
5. **CMOS did not wait.** It improved by a factor of two every two years.

The fifth reason is the most general. A rival must be better than what silicon will be
*on the day the rival is ready*.

## The second attempt

Around 2010, InGaAs was studied seriously as the n-channel for silicon chips. Not for
more speed, but for the *same speed at a lower voltage*, since [the energy goes with
V²](electronics.md#why-a-gate-takes-energy). Del Alamo's review sums up the case
[[Ala11]](bibliography.md#ala11). Traps were tamed with aluminium oxide, laid down one
atomic layer at a time. Good transistors were made, but not better by enough, once they
were as short and as leaky as real ones must be. The strained silicon fin won.

So where will the family meet logic? **At its edge.** Lasers of indium phosphide are
being bonded to silicon photonic chips, and fast converters to processors. The digital
part stays silicon.

> **For synthesis:** the InP and GaAs chips that exist today contain a little logic,
> such as multiplexers at 100 gigabits per second. There the favourite circuit is
> **current-mode logic**: a constant current is steered to one of two sides. Each signal
> exists together with its inverse, *so an inversion costs nothing*, as you simply swap
> two wires. The AIG, which treats inversions as free, is in a sense a better model of
> this than of CMOS.

## Check yourself

<details>
<summary>What is the gap of a laser for 1550 nm?</summary>

1240 / 1550 = 0.8 eV.

</details>

<details>
<summary>Why grow In<sub>0.53</sub>Ga<sub>0.47</sub>As, and not simply InAs, which is faster still?</summary>

At 53% its spacing equals that of indium phosphide, so the layer has no strain and can
be of any thickness. InAs is 3% off, and its gap of 0.35 eV would leak.

</details>

**Read more:** [[Ala11]](bibliography.md#ala11); [[Mim80]](bibliography.md#mim80).
