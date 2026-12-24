# How to judge a material

Advertisements for new materials quote the number at which they win. An honest
comparison starts from a *job*, works out what limits that job, and only then looks up
the property. This chapter does it for four jobs. The answers differ, and that is the
main point.

## The table

Rounded values for pure crystals at room temperature. Sources differ by 10 to 30%, and
more for the critical fields of new materials. [[Iof]](bibliography.md#iof) has measured
data for most of them.

| Material | Gap, eV | Kind | Electrons, cm²/Vs | Holes, cm²/Vs | Field, MV/cm | Heat, W/m·K |
|---|---:|---|---:|---:|---:|---:|
| Germanium | 0.66 | indirect | 3900 | 1900 | 0.1 | 60 |
| Silicon | 1.12 | indirect | 1400 | 450 | 0.3 | 150 |
| Gallium arsenide | 1.42 | direct | 8500 | 400 | 0.4 | 50 |
| Indium phosphide | 1.34 | direct | 5400 | 200 | 0.5 | 70 |
| Silicon carbide, 4H | 3.26 | indirect | 950 | 120 | 2.5 | 400 |
| Gallium nitride | 3.4 | direct | 1200 | 10–30 | 3.3 | 150–250 |
| Gallium oxide | 4.8 | indirect | 200 | none | 8 | 10–30 |
| Diamond | 5.5 | indirect | 3800 | 3000 | 10 | 2200 |
| Aluminium nitride | 6.1 | direct | 300 | – | 12 | 300 |

*Electrons* and *holes* are their mobilities, *field* is the critical field, and *heat* the
heat conduction. In the electron gas of a transistor, gallium nitride reaches 2000. The
fields of gallium oxide and aluminium nitride are estimates.

Read down the column of the holes. It is the shortest summary of why logic is made of
silicon.

## Job 1: hold a high voltage, and conduct well

A power switch must block, say, 1000 V when off, and have as little resistance as
possible when on. Let us derive which material is best.

When off, the voltage falls across a layer of thickness W without free carriers. The
field in it is a triangle, highest at one end. The area under it is the voltage. The
peak may not exceed the critical field E:

```text
V = E × W / 2          so     W = 2 V / E
```

The slope of the triangle comes from the fixed charge of the N dopants in the layer:

```text
E = q × N × W / ε      so     N = ε × E² / (2 q V)
```

When on, the same layer is a resistor with N electrons per volume:

```text
R × area = W / (q × N × mobility) = 4 V² / (ε × mobility × E³)
```

There it is: **the resistance falls with the cube of the critical field**. A better
field lets the layer be thinner (once), *and* more heavily doped (twice). The lower part
of the fraction, ε × mobility × E³, is **Baliga's figure of merit**
[[Bal82]](bibliography.md#bal82).

| Material | Thickness for 1000 V | Least resistance × area | Figure of merit, silicon = 1 |
|---|---:|---:|---:|
| Silicon | 67 µm | 100 mΩ·cm² | 1 |
| Silicon carbide | 8 µm | 0.3 mΩ·cm² | about 330 |
| Gallium nitride | 6 µm | 0.12 mΩ·cm² | about 870 |
| Gallium oxide | 2.5 µm | 0.04 mΩ·cm² | about 2300 |
| Diamond | 2 µm | 0.002 mΩ·cm² | about 50,000 |

Because of the cube, an error of 20% in E changes the result by more than 70%. So treat
these numbers as orders of magnitude. They are limits, too. Silicon has ways round its
own (the *superjunction*, the *IGBT*), and real devices in the other materials have not
reached theirs.

Notice the mobility of gallium oxide: a seventh of silicon's, and it wins all the same.
**For power, the field matters most.**

## Job 2: amplify at a high frequency

A carrier must cross the device within the period of the signal. The shorter the device
the faster, but a shorter device holds less voltage. The product of the highest voltage
and the highest frequency is fixed by the material [[Joh65]](bibliography.md#joh65):

```text
V × f  =  critical field × saturation velocity / (2 π)
```

For silicon this is about 0.5 × 10¹² volts per second, and for gallium nitride about 27
times more. This is why the power amplifiers of radar and of mobile base stations are
made from it. If the voltage is small anyway, as in the receiver of a phone or a radio
telescope, mobility decides, and gallium arsenide and indium phosphide win.

## Job 3: make light

The gap must be direct, and must fit the colour. Nothing else counts first. Silicon is
out, whatever its price.

## Job 4: compute

Logic needs none of these fields. A supply of 0.7 V over a few nanometres of channel is
well within the reach of silicon. Go through [the
list](transistors.md#what-a-logic-switch-must-do):

- The critical field is of almost no use. The delay is R × C with a C that is mostly
  *wire*.
- A wide gap makes the off state better than needed.
- High mobility helps to lower the voltage, but at 20 nm of channel length, speeds are
  near saturation anyway.
- The 60 mV wall is the same for all.
- Holes, defects, interfaces, price and equality decide.

So a material may be 870 times better than silicon in Baliga's sense, and still worse
for a processor. **The figure of merit belongs to the job, not to the material.**

## The bill

There is a fifth question, for each job. In 2026 a rough order of the wafer sizes in
volume production is: silicon 300 mm; silicon carbide 150 to 200 mm; gallium arsenide
150 to 200 mm; indium phosphide 75 to 150 mm; gallium nitride as a layer on silicon of
150 to 200 mm, with 300 mm arriving. The area grows with the square of the diameter, and
most costs are per wafer. A cheap wafer of a worse material often wins.

## Check yourself

<details>
<summary>A new material has twice silicon's critical field, with the same mobility and permittivity. How much lower is the resistance of a power switch?</summary>

2³ = 8 times.

</details>

<details>
<summary>Gallium arsenide has six times the electron mobility of silicon. Why is there no gallium arsenide laptop processor?</summary>

Its holes are no faster than silicon's, so CMOS is lopsided. It has no good native
oxide, its wafers are smaller, dearer and more fragile, and with short channels the
speed is limited by saturation and by wires.

</details>

<details>
<summary>Derive how the resistance changes if the blocking voltage doubles.</summary>

It grows with V², so four times. Real silicon devices are worse still, about V to the
power 2.5, because the critical field itself falls a little in lightly doped layers.

</details>

**Read more:** [[Bal82]](bibliography.md#bal82); [[Tsa18]](bibliography.md#tsa18)
compares figures of merit for the widest gaps.
