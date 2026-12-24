# Junctions and transistors

We have a material whose carriers we can order. Now we build a switch from it: a device
where one voltage decides whether a current flows somewhere else.

## The p–n junction

Put n-type and p-type silicon together. On one side there are many free electrons, on
the other many holes. Random motion spreads both across the boundary, where they meet
and cancel. But the dopant atoms stay behind, fixed in the crystal, and now their charge
is no longer balanced: positive on the n side, negative on the p side.

These fixed charges make a field, which pushes electrons and holes back. The spreading
stops when push and spread balance. What is left at the boundary is a zone with a strong
field and no free carriers, the **depletion region**. With 10¹⁷ dopants on both sides it
is about 150 nm wide, and holds a voltage of 0.83 V.

- Apply a voltage *against* the built-in one. The hill gets lower, and carriers pour
  over it. As their energies are spread by heat, the current grows by e for each 26 mV.
- Apply a voltage *with* it. The hill gets higher, and nothing flows, until the critical
  field is reached.

That is a **diode**, a one-way valve. Three of its features come back all through the
next chapters: a charge that is fixed, a field that it makes, and an exponential in V /
(k T / q).

## A junction between two materials

If the two sides are *different semiconductors*, the bands themselves have a step at the
boundary: a **heterojunction**. Electrons roll down the step and collect at its foot, in
a layer only a few nanometres thick.

Now use this. Dope the material with the wide gap, and leave the other one pure. The
electrons leave their dopants, fall over the step, and run along the pure side, where
nothing is in their way. This separates carriers from the atoms that gave them, and the
mobility is very high. Mimura and his colleagues built a transistor on this idea in 1980
[[Mim80]](bibliography.md#mim80), the **HEMT**, *high electron mobility transistor*. The
thin conducting layer is called a **two-dimensional electron gas**, or **2DEG**.

## The field-effect transistor

The first transistor, in 1947, was made of germanium [[BB48]](bibliography.md#bb48). The
kind that fills today's chips is the **MOSFET**, *metal-oxide-semiconductor field-effect
transistor*.

<figure>
{{#include figures/mosfet.svg}}
<figcaption>An n-channel MOSFET from the side.</figcaption>
</figure>

It is a capacitor whose lower plate is a semiconductor. Source and drain are n-type, and
the body between them is p-type. Whichever way the voltage points, one of the two
junctions blocks. Now put a positive voltage on the gate. No current can pass the
insulator, but the field does. It pushes the holes away, and then collects electrons at
the surface. The p-type surface *acts* n-type, and source and drain are connected.

The gate voltage at which this happens is the **threshold voltage**. Above it, the
charge in the channel follows the capacitor rule, and the current is that charge in
motion:

```text
charge  = C × (V_gate − V_threshold)
current = charge per length × speed
```

Now the material's properties enter. In a long transistor the speed is mobility × field.
In a very short one it nears the saturation velocity. **A good transistor needs a high
speed of the carriers and a large gate capacitance.** The second is why insulators
became thinner and thinner.

Exchange n and p, and you get the **p-channel** transistor. It conducts with holes, and
switches on when the gate is *low*.

## CMOS: a gate from two switches

Connect a p-channel transistor to the supply and an n-channel transistor to ground. Join
their gates, and join their drains:

| Input | n-channel | p-channel | Output |
|---|---|---|---|
| 0 | off | on | pulled to 1 |
| 1 | on | off | pulled to 0 |

This is an inverter, and it has a wonderful property. **In either state, one of the two
is off, so no current flows from the supply to ground.** Energy is used only for
switching. With one kind of transistor only, a gate needs a resistor in place of the
other, and burns power for half of its life. That is why every material is asked: *do
you have good electrons **and** good holes?* Most do not.

Larger gates follow the same plan. For a NAND, two n-channel transistors in series pull
down, only if both inputs are 1, and two p-channel ones in parallel pull up. A NOR has
the slow p-channel ones in series, which is worse. So libraries lean towards NANDs. And
since a single stage always inverts, AND is a NAND plus an inverter. The [table in Part
I](bits-and-gates.md#where-transistors-come-in) is now explained by the speed of holes.

## The 60 millivolt wall

Below the threshold, the channel is not quite off. A hill remains between source and
drain, and the electrons on the source side have a spread of energies given by heat.
Those at the top of the spread get over it. Lower the gate voltage by ΔV, and the hill
grows by at most ΔV. The current falls by the factor exp(q ΔV / k T). To make it ten
times smaller you need

```text
ln(10) × k T / q  =  60 mV        at room temperature
```

This **subthreshold swing** is a floor. No better material changes it, since there is no
property of the material in it. It has large consequences:

- An off current that is 100,000 times smaller than the on current needs 5 × 60 = 300 mV
  of gate voltage, just for being off.
- So the threshold cannot be lowered much, so the supply cannot either, and the V² in
  the energy is stuck. Supplies went from 5 V to about 1 V by the early 2000s. Since
  then they have crept to about 0.7 V.
- Lowering the threshold by 0.1 V makes the leakage about 50 times larger. Libraries
  therefore offer the same cell with several thresholds, and synthesis chooses fast
  leaky cells only on critical paths.

There are only two ways round it. Cool the chip (at 77 K the floor is 15 mV). Or build a
switch that does not rely on climbing a hill.

## Scaling, and how it ended

In 1974, Dennard and his colleagues showed what happens if all lengths and all voltages
shrink by the same factor k [[Den74]](bibliography.md#den74):

| Quantity | Changes by |
|---|---|
| Fields | not at all |
| Capacitance | 1/k |
| Delay | 1/k |
| Energy, C × V² | 1/k³ |
| Transistors per area | k² |
| Power per area | not at all |

A smaller transistor was better in everything, and for thirty years each generation gave
more of them at higher speed for the same heat. Then two walls came at once:

- **The voltage stopped**, because of the 60 mV.
- **The insulator stopped.** At about 1.2 nm of silicon dioxide, five atoms, electrons
  tunnel straight through. Each nanometre of thickness changes that leakage by some five
  powers of ten. The answer was an insulator with a higher permittivity, based on
  **hafnium oxide**, which gives the same capacitance at a greater thickness.

Since then the count of transistors still grows, but the power per area does not stay
constant by itself. So clock rates stopped near 4 to 5 GHz, and part of a chip has to be
dark at any moment [[Esm11]](bibliography.md#esm11). This is the reason for multicore
processors, [GPUs](gpu.md) and [accelerators](accelerators.md), which a later part of
this book describes.

## Short channels, and new shapes

Bring source and drain close together, and the drain begins to control the channel as
well. The gate loses its grip, and the transistor leaks. The cure is geometry: let the
gate reach around the channel, and make the channel thin.

| Shape | The gate touches | Since about |
|---|---|---|
| Planar | the top | the 1960s |
| FinFET: the channel is an upright fin [[His00]](bibliography.md#his00) | three sides | 2011 |
| Gate-all-around: a stack of sheets [[Lou17]](bibliography.md#lou17) | four sides | 2022 |

A simple rule says how short a channel may be: some multiple of its thickness. The
thinnest possible channel is a crystal one molecule thick. That is the case for
[two-dimensional materials](thin-materials.md).

A fin or a sheet brings a new kind of arithmetic. You cannot order 1.37 fins. Drive
strength now comes in whole steps, and cell libraries show it.

## What a logic switch must do

We can now write the specification that every candidate in the next part has to face:

1. **Off is off:** at least 10⁴ to 10⁶ between on and off.
2. **On is on:** a high current at a low voltage.
3. **Gain:** the output of one gate drives the next ones, and restores a weak signal to
   a full 0 or 1. Without this, noise adds up from gate to gate.
4. **Isolation:** the output does not act back on the input.
5. **Both kinds**, n and p, of similar strength, or some other way to waste no power.
6. **Many and equal:** thousands of millions on a chip, all alike.
7. **It lives with wires**, which must be charged whatever the switch is.

A device that is brilliant at one of these and fails another is a good sensor, amplifier
or power switch, and not a logic gate. Keep the list at hand.

## Check yourself

<details>
<summary>Why does CMOS need both kinds of transistors? Why not use n-channel ones for both?</summary>

An n-channel transistor that pulls up switches itself off when its output nears the gate
voltage minus the threshold. The 1 is not a full 1. A resistor pulls up fully, but draws
current whenever the output is 0.

</details>

<details>
<summary>What swing would allow a supply of 0.3 V with the same ratio of on and off?</summary>

If 0.3 V of a 0.7 V supply was spent on five powers of ten at 60 mV, then, keeping the
proportions, five powers of ten must fit in about 0.13 V: about 26 mV per power of ten.

</details>

<details>
<summary>In a channel of 20 × 20 × 10 nm with 10¹⁸ dopants per cm³, how many dopants are there?</summary>

Four. And by chance it may be two or six, so no two transistors have the same threshold.
Modern channels are left undoped, and the metal of the gate sets the threshold.

</details>

**Read more:** [[Sze]](bibliography.md#sze); [[WH]](bibliography.md#wh) on CMOS;
[[Den74]](bibliography.md#den74), which is short and readable.
