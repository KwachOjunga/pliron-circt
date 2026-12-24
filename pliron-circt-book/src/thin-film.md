# Electronics on glass and plastic

Every material so far was a crystal, on a wafer. A screen is a metre wide, and there is
no wafer of that size. A label on a milk carton should cost a cent. For these, one gives
up the crystal, and asks: how good can a *disordered* semiconductor be?

## Disorder, from first principles

In a crystal, an electron is a wave that spreads through equal, evenly spaced atoms.
Disturb the order, and it scatters all the time, or gets stuck in some corner. In
**amorphous silicon**, silicon without long-range order, bonds point in random
directions. The mobility falls from 1400 to about 1. That was enough for the first flat
screens, whose pixels must be set only sixty times a second.

Now a surprise. In certain oxides the electrons use orbitals of the *metal* atoms that
are large and *round*. If they overlap, they overlap in any arrangement, straight or
crooked, since a ball looks the same from every side. **Disorder hardly matters.** In
2004 Nomura, Hosono and others made transistors from amorphous indium gallium zinc
oxide, **IGZO**, at room temperature, on plastic, with a mobility near 10
[[Nom04]](bibliography.md#nom04).

| Material | Electron mobility | Holes | Made at | Used in |
|---|---:|---|---|---|
| Amorphous silicon | 1 | no | 300 °C | cheap screens |
| IGZO | 10 to 50 | no | room temperature to 400 °C | large and efficient screens |
| Polycrystalline silicon, melted by laser | 50 to 100 | yes | under 600 °C, on glass | phone screens |
| Organic semiconductors | 1 to 10, usually holes | mostly holes | can be printed | flexible sensors, research |

IGZO has another gift. Its gap is over 3 eV, and it has practically no holes. The off
current is among the lowest of any transistor, by several powers of ten less than
silicon's. A charge put on a capacitor behind it stays for minutes or more. A screen can
stop refreshing a still image. And, more to our subject, it is a serious candidate for
[**memory cells stacked on top of logic**](memory.md#other-memories-that-hold-charge).

The other side of having no holes you know by now: **no CMOS**. IGZO logic is n-only,
with a load, and a static current.

## A processor on plastic

In 2021 Arm and PragmatIC showed a 32-bit processor, an Arm Cortex-M0+ variant, on a
plastic film, in n-type metal oxide technology, with [18,334 gates in NAND2
units](https://www.nature.com/articles/s41586-021-03625-w), at up to 29 kHz and 21
milliwatts [[Big21]](bibliography.md#big21).

Put these figures side by side. The same function in modern silicon takes well under a
microwatt of switching power at that speed, in a thousandth of a square millimetre or
so. Nearly all of the 21 mW is static current, for loads that burn while the chip waits.
Flexible electronics does not compete with silicon. It competes with *no electronics at
all*, in places where silicon is too stiff or its packaging too expensive.

> **For synthesis:** the rules are those of [n-only
> logic](gan-logic.md#what-changes-for-a-synthesis-tool): count gates. Add one more
> thing: the transistors change as they age and as the film bends. The library's corners
> lie much further apart, and a design needs wide margins. Low speed makes that
> affordable.

## Check yourself

<details>
<summary>Why does an amorphous semiconductor with directional bonds conduct so much worse than IGZO?</summary>

Its electrons move between orbitals that must point at each other. Bend a bond, and the
overlap falls, so electrons are trapped or scattered. Round orbitals always overlap.

</details>

**Read more:** [[Nom04]](bibliography.md#nom04); [[Big21]](bibliography.md#big21).
