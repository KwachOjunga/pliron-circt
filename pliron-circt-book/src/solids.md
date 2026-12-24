# Why some solids conduct

Copper conducts. Glass does not. Silicon does neither well, which turns out to be the
most useful answer of the three. This chapter explains the difference from the
behaviour of single electrons.

## Two rules about electrons

From quantum mechanics we take two facts, and use nothing else:

1. **An electron bound to an atom can only have certain energies.** They are like
   the steps of a staircase. In between there is nothing.
2. **No two electrons can be in the same state** (the Pauli principle). Each step has
   a fixed number of places. When they are full, the next electron must go higher.

## From steps to bands

Bring two equal atoms close together. Their electrons now feel both nuclei, and each
step splits into two that lie slightly apart, since the two electrons may not share
one state. With three atoms, a step becomes three. A crystal has some 10²² atoms per
cubic centimetre, so each step becomes that many, so close together that they form a
continuous **band** of allowed energies.

Between the bands there may be energies that no electron can have. That is a **band
gap**.

Now fill the bands from the bottom with the electrons that the atoms bring along. The
highest full band is the **valence band**. The next one up is the **conduction
band**.

<figure>
{{#include figures/bands.svg}}
<figcaption>Shaded: filled with electrons. Dots: the few electrons that heat has lifted, and the holes they left.</figcaption>
</figure>

## A full band carries no current

To carry current, an electron must gain a little speed, and so a little energy. It
needs an empty state just above its own. In a full band there is none, like a car
park with every space taken: nothing can move.

- In a **metal**, a band is only partly full, or two bands overlap. Empty states are
  right there. It conducts, always.
- In an **insulator**, the valence band is full and the gap is large. Nothing moves.
- A **semiconductor** is an insulator with a smaller gap. A few electrons do get
  across.

The last two differ only in degree. That matters for later chapters, where gallium
oxide, with a gap that was once called insulating, is used as a semiconductor.

## Heat, and why the gap is in an exponent

What lifts an electron over the gap is heat. At temperature T, the typical energy of
random motion is k × T, which at room temperature is **0.026 eV**. Silicon's gap is
1.12 eV, some 43 times more. The chance of getting that much by luck falls
exponentially:

```text
carriers per cm³  ≈  (available states) × exp( −gap / (2 k T) )
```

The 2 is there because every lifted electron leaves an empty place behind, and the
two share the cost. Look at what an exponent does:

| Material | Gap, eV | Carriers at 27 °C, per cm³ | At 500 °C |
|---|---:|---:|---:|
| Germanium | 0.66 | 2 × 10¹³ | 2 × 10¹⁷ |
| Silicon | 1.12 | 10¹⁰ | 2 × 10¹⁶ |
| Gallium arsenide | 1.42 | 2 × 10⁶ | 2 × 10¹⁴ |
| Gallium nitride | 3.4 | 3 × 10⁻¹⁰ | 4 × 10⁸ |

(These are estimates with a gap that does not change. Real gaps shrink a little when
hot, so the true values on the right are higher.)

The gap grows threefold from silicon to gallium nitride, and the number of carriers
falls by about twenty powers of ten. For gallium nitride the formula gives less than one
such electron in a whole cubic metre. A perfect crystal of it would be a perfect
insulator.

This explains an important fact about chips. A transistor works only as long as the
designer's own carriers outnumber those made by heat. Hot silicon drowns in them. A
**wide-gap** material does not, and keeps working at temperatures where
metal begins to glow.

## Holes

The empty place left in the valence band is as interesting as the electron that left.
A neighbour can move into it, which moves the empty place the other way. It is
simplest to describe this as a *positive* particle that moves: a **hole**. Think of a
bubble in water. The water falls, but it is the bubble you watch.

So a semiconductor has two kinds of carriers: electrons in the conduction band, and
holes in the valence band. CMOS needs both.

## Doping: carriers to order

Pure silicon is nearly useless. The trick that makes electronics possible is to add
a few foreign atoms.

Silicon has four outer electrons and uses all four to hold on to four neighbours. Put
in a **phosphorus** atom, with five. Four are used, and the fifth is left over. How
tightly is it held? Like the electron of a hydrogen atom, for which the binding energy
is 13.6 eV, but with two corrections. The crystal around it weakens the pull by its
permittivity, 11.7, which counts squared. And the electron behaves as if it were
lighter:

```text
13.6 eV × 0.26 / 11.7²  ≈  0.026 eV
```

The measured value for phosphorus is 0.045 eV. For an estimate from such simple
means, that is good. It is close to k × T, so at room temperature nearly all of these
electrons are free. That is an **n-type** semiconductor. **Boron**, with three outer
electrons, leaves a hole instead, and gives **p-type**.

One phosphorus atom for every 500,000 silicon atoms (10¹⁷ per cm³) lowers the
resistivity from about 300,000 to about 0.1 ohm centimetre. **No other property of any
material can be changed over so many powers of ten so precisely.** That is why the
semiconductor, and not the metal, is the material of electronics.

The estimate also warns us. In a wide-gap material the permittivity is smaller and the
masses larger, so the carriers are held more tightly. In gallium nitride, holes from
the usual dopant, magnesium, are held by about 0.2 eV. Only about one in a hundred is
free. We will meet the consequences in the chapters on materials.

## How fast do carriers move?

Without a field, electrons fly about at random and get nowhere. A field adds a slow
drift. An electron is accelerated until it hits something (a vibrating atom, a dopant,
a defect), forgets its direction, and starts again:

```text
drift speed = mobility × field          mobility = q × (time between hits) / mass
```

The **mobility** is the first number to look up for any semiconductor. For electrons in
silicon it is 1400 cm²/Vs, so the time between hits is about 0.2 picoseconds. There
are two ways to a high mobility:

- **a small effective mass.** An electron in a crystal is a wave spread over many
  atoms. The crystal's pull is absorbed into a changed mass, which comes from the
  curvature of the band. In gallium arsenide it is 0.06 of the free electron's mass,
  and the mobility is 8500;
- **few obstacles.** Colder, purer and more perfect crystals help. So does keeping the
  electrons away from the dopants that gave them, an idea that will return.

Holes are usually slower than electrons. In silicon, the factor is about three. This is why the
pull-up transistors of a CMOS gate were traditionally drawn wider, and why a NAND is
better than a NOR, as we shall see.

### The speed limit

Double the field, and the speed doubles, but only at first. A fast electron has enough
energy to set the crystal vibrating, and loses it again at once. The speed levels off
at the **saturation velocity**, about 10⁷ cm/s in silicon. Modern transistors are so
short that their electrons run near this limit for much of the way.

### The breaking point

Raise the field further, and a carrier gains enough energy between two hits to knock
another electron over the gap. Then there are two, then four: an avalanche. The
material breaks down. The field at which this happens is the **critical field**. It
grows steeply with the gap, as a wide gap is hard to jump:

| | Silicon | Silicon carbide | Gallium nitride |
|---|---:|---:|---:|
| Gap, eV | 1.12 | 3.26 | 3.4 |
| Critical field, MV/cm | 0.3 | 2.5 | 3.3 |

Three times the gap gives ten times the field. That one fact is the business case of
two industries.

## Light: direct and indirect gaps

When an electron falls back into a hole, the energy of the gap must go somewhere. It
can leave as light, with a wavelength of

```text
wavelength in nanometres = 1240 / (gap in eV)
```

Gallium nitride gives 365 nm, which is ultraviolet. Silicon would give 1100 nm,
infrared, but it hardly shines at all. An electron has momentum as well as energy, and
light carries almost none. In **direct-gap** materials (GaAs, InP, GaN) the lowest
electrons and the highest holes have the same momentum, so they can meet and shine. In
silicon and germanium, whose gap is **indirect**, they do not, and a vibration of the
crystal must take the difference. That is rare, and the energy becomes heat instead.

So silicon can detect light and guide it, but it makes a poor lamp.

## Check yourself

<details>
<summary>Why is a semiconductor with a gap of 0.2 eV a bad choice for logic at room temperature?</summary>

The exponent is −0.2 / 0.052 ≈ −4 rather than −22. Heat makes so many carriers that the
transistor cannot be switched off.

</details>

<details>
<summary>Why does glass become a better insulator, and copper a better conductor, when cooled?</summary>

In glass, fewer carriers cross the gap. In copper their number does not change, but the
atoms vibrate less, so the electrons collide less often.

</details>

<details>
<summary>Which gap would you need for a green lamp, about 530 nm?</summary>

1240 / 530 = 2.3 eV. It must also be direct.

</details>

**Read more:** [[Sze]](bibliography.md#sze) opens with this physics in full;
[[Iof]](bibliography.md#iof) has measured values for many materials.
