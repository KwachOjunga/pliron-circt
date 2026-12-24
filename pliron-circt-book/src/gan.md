# Gallium nitride: the material

Gallium nitride, **GaN**, lights our rooms, charges our phones and drives our radar. It does all three for reasons that
can be worked out from its bonds. This chapter derives them. The next one builds devices, and the one after asks
whether GaN can compute.

## What it is made of

**Gallium** is a soft metal that melts in the hand, at 30 °C. It is about as common as lead, but no ore is mined for it. It is a
by-product of making aluminium, from bauxite that contains about 50 parts per million. China makes 99% of the
world's raw gallium, by the count of the U.S. Geological Survey, and restricted its export from 2023
[[USGS]](bibliography.md#usgs). A wafer needs very little, but a supply chain with a single link is part of an engineer's
decision.

**Nitrogen** is four fifths of the air, but as N₂, one of the most strongly bound molecules there are. So one uses ammonia,
which splits at high temperature.

## Why the gap is wide

Take gallium arsenide and replace arsenic by nitrogen, two rows up in the periodic table. Nitrogen is far smaller, and pulls
on electrons much harder. Two things follow. The bonds are short (0.195 nm rather than 0.245), and they are strongly polar. Both make it
harder to free an electron. The gap goes from 1.42 to **3.4 eV**.

From that number alone, and the [rules we found](solids.md), you can predict:

| Consequence | Because |
|---|---|
| A critical field of 3.3 MV/cm, 11 times silicon's | the gap is hard to jump |
| No carriers made by heat, even at 500 °C | the gap is in the exponent |
| Light of 365 nm, in the ultraviolet | 1240 / 3.4, and the gap is direct |
| Good heat conduction, better than silicon's in a good crystal | stiff bonds, one light atom |
| Resistance to radiation | atoms are hard to knock out of their places |
| Hard to grow, dope and etch | the same bonds |

The holes are a sad entry. The valence band of GaN is flat, so holes are heavy, more than the mass of a free electron. And
magnesium, the only useful acceptor, holds its hole with about 0.2 eV. At room temperature about one in a hundred is free. The
mobility of these holes is 10 to 30 cm²/Vs. For years nobody could make p-type GaN at all, because hydrogen from the ammonia attached
itself to the magnesium and silenced it. Akasaki, Amano and Nakamura found out how to drive it off.

## A crystal with a built-in charge

Now the most peculiar property. We go slowly, as everything else depends on it.

**Step 1: a layer of dipoles.** In the hexagonal crystal, gallium and nitrogen lie in alternating planes, stacked along one
axis. Gallium is slightly positive and nitrogen slightly negative. If the four bonds of each atom were exactly symmetric, the
effects would cancel. They are not quite. Each cell of the crystal is a tiny battery, all pointing the same way. This is **spontaneous polarization**.

**Step 2: inside, nothing shows.** The positive end of each cell touches the negative end of the next. The charges cancel, except at
the two outer faces.

**Step 3: a boundary between two materials.** Grow aluminium gallium nitride, **AlGaN**, on top of GaN. Its cells are stronger
batteries. At the boundary, the ends no longer cancel. What is left over is a sheet of charge, fixed in place, that belongs
to no dopant and no impurity. It is a property of the boundary itself.

**Step 4: strain adds more.** The atoms in AlGaN are a little closer together. Grown on GaN, it is stretched to fit. Stretching a polar
crystal shifts its charges. That is the **piezoelectric** effect, known from quartz lighters. In this case it has the same sign as the first.

Put in numbers for a barrier with 25% aluminium, using the constants that Ambacher and his colleagues
collected [[Amb99]](bibliography.md#amb99):

| | Charge, in electrons per cm² |
|---|---:|
| Different spontaneous polarization | 8.1 × 10¹² |
| Strain of 0.6% | 5.7 × 10¹² |
| Sum: fixed positive charge at the boundary | **1.4 × 10¹³** |

## The electron gas

A sheet of positive charge attracts electrons. They collect just below the boundary, on the GaN side, since the conduction band of AlGaN is higher by
about 0.35 eV and keeps them out. This is the [two-dimensional electron
gas](transistors.md#a-junction-between-two-materials) again, but with an essential difference. In gallium arsenide the
electrons come from dopants. **Here nobody added a dopant.**

Where do they come from, then? From states at the outer surface of the AlGaN. In a very thin barrier they stay there.
As the barrier grows thicker, the polarization raises them in energy, until they lie above the empty states at the lower boundary, and
fall in. This is why there is a smallest thickness, a few nanometres, below which there is no gas. Remember that for the
next chapter.

How many electrons? The polarization charge asks for 1.4 × 10¹³. A part of it is balanced by charge at the surface, over the
capacitance of the barrier. Solving this for a barrier of 20 nm gives

```text
n = 1.1 × 10¹³ electrons per cm²
```

which is several times what gallium arsenide achieves, and matches what is measured. The gas is in *pure* GaN, without dopants to
collide with. The mobility reaches about 2000 cm²/Vs. That is less than twice silicon's in bulk, but ten times what silicon's own
electrons have in the channel of a small transistor. The resistance of this sheet, for a square of any size:

```text
1 / (q × n × mobility) = 1 / (1.6 × 10⁻¹⁹ × 1.1 × 10¹³ × 2000)  ≈  300 ohms
```

So a layer a few nanometres thin, in a crystal that ought to be an insulator, conducts very well, and the rest of the crystal
holds off high voltage. **Normally one must choose between many carriers and a high field**, as dopants give both the carriers and the slope
of the field. Polarization supplies the carriers without dopants. That is why the transistor works.

Khan and others showed the first such transistor in 1993 [[Kha93]](bibliography.md#kha93).

## Growing it

Large GaN crystals are [hard to make](crystals.md#when-there-is-no-melt-to-pull-from), so nearly all GaN is a thin layer on something else.

| On | Mismatch | Heat conduction of the wafer | Price | Used for |
|---|---:|---|---|---|
| Sapphire | +16% | poor | low | LEDs, some power devices |
| Silicon carbide | +3.5% | excellent | high | radar, base stations |
| Silicon | −17% | good | lowest, up to 300 mm | power switches |
| GaN itself | 0 | good | highest | lasers, vertical devices |

For the longest time, layers of GaN came out rough and cracked. The breakthrough came in 1986, when Amano and others first grew a thin, poorly
ordered layer of aluminium nitride at a low temperature [[Ama86]](bibliography.md#ama86). It is a soft bed. The GaN on it
begins as many islands, which then grow sideways and join into a smooth film.

On silicon, one more problem comes up. At high temperature gallium attacks silicon ("melt-back"), so aluminium nitride must seal the
surface first. Then comes a stack of layers with less and less aluminium. Each layer is squeezed to fit the one below it. This stored compression is
used up during cooling, when the GaN shrinks 0.3% more than the silicon. The last part of the stack is made
insulating with carbon atoms, which catch stray electrons.

Even so, 10⁸ to 10⁹ dislocations per cm² remain. **In silicon that would be a disaster. In GaN, devices work.** A transistor can live with them
because its electrons flow sideways, across the lines and not along them. A lamp can live with them because its electrons and holes
meet and shine in small places before they reach one. But the dislocations are paths for leakage, and they are one reason why GaN circuits with thousands of millions
of transistors are far away.

## Check yourself

<details>
<summary>Would a cubic crystal of GaN have an electron gas at the boundary without doping?</summary>

Not in the usual growth direction. In the cubic form the bonds' polarizations cancel, so there is no spontaneous part, and strain in that
direction gives none either. It exists, and it is studied for this very reason: some devices, such as green LEDs, suffer from the built-in field.

</details>

<details>
<summary>What does more aluminium in the barrier change?</summary>

Both parts of the charge grow, and so does the number of electrons. But the strain grows too. The critical thickness falls, and at some point the
barrier cracks.

</details>

<details>
<summary>The barrier is 20 nm thick. Is the electron gas closer to the surface than in a silicon MOSFET?</summary>

No, much further. The gate insulator of a modern silicon transistor is equal to about 1 nm of oxide. So the gate capacitance of a GaN HEMT is
smaller, and it switches with less charge, but its gate has less control when the channel is very short.

</details>

**Read more:** [[Amb99]](bibliography.md#amb99) for the electron gas; [[GaN18]](bibliography.md#gan18), a roadmap by more than sixty authors.
