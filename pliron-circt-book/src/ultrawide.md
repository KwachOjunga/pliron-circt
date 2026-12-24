# Gallium oxide, diamond and aluminium nitride

If a gap of 3.4 eV is good for power, why not more? Three materials with **ultra-wide
gaps** are being developed. Each has a gift, and each has one missing piece. The review
by Tsao and others is the best map [[Tsa18]](bibliography.md#tsa18).

## Gallium oxide

**The gift: it can be pulled from a melt.** Ga₂O₃ melts at about 1800 °C under normal
pressure. So wafers can be made as those of silicon are, and with few defects. Its gap
is 4.8 eV and its expected critical field 8 MV/cm, 27 times silicon's. The first
transistor on a single crystal was reported in 2012 [[Hig12]](bibliography.md#hig12).

**The missing pieces: heat and holes.**

- It conducts heat at 10 to 30 W/m·K, a tenth of silicon or less. The crystal has a low
  symmetry and many atoms in each cell, so vibrations scatter constantly. A device that
  can control enormous power but not shed its own heat has to be thin, and to be bonded
  to something better.
- Its valence band is made of states that sit tightly on single oxygen atoms. A hole
  there distorts the lattice around it and traps itself. There is no practical p-type
  gallium oxide. So there are no p–n junctions, and one uses nickel oxide, a different
  material, as a substitute.

Wafers of 150 mm have been sampled, and Japanese makers plan [volume from
2029](https://sj.jst.go.jp/news/202602/n0205-01k.html). Pearton and others give the
details [[Pea18]](bibliography.md#pea18).

## Diamond

**The gift: nearly everything.** Gap 5.5 eV, critical field about 10 MV/cm, fast
electrons *and* fast holes, and the best heat conduction of any bulk material, five
times copper's. On paper it is the ideal semiconductor.

**The missing piece: carriers.** Apply the [estimate for
dopants](solids.md#doping-carriers-to-order). With a permittivity of 5.7, and heavier
masses, the carriers are bound tightly: 0.37 eV for boron and 0.57 eV for phosphorus. At
room temperature only a fraction of a per cent of the boron atoms gives its hole, and
phosphorus gives almost nothing. The motorway is perfect, but there are no cars.

There is a trick. A diamond surface covered with hydrogen, in contact with certain
molecules or oxides, loses electrons to them, and a gas of holes forms below. Again,
carriers from a *boundary*, as in [GaN](gan.md#the-electron-gas).

Large single crystals remain small, measured in millimetres to a few centimetres. The
first large use of diamond in electronics is likely to be as a **heat spreader**: a film
grown on, or bonded to, a hot chip of another material [[WB08]](bibliography.md#wb08).

A curiosity with a future: a nitrogen atom beside an empty place in diamond holds a
single electron spin, which can be read by light at room temperature. It makes a very
fine magnetic sensor.

## Aluminium nitride

**The gift: it belongs to GaN's family.** A gap of 6.1 eV, and good heat conduction. It
has the strongest polarization of the group, so it can form electron gases with GaN, or
with AlGaN. It is already used as a seed layer in every GaN-on-silicon wafer, as the
vibrating film in the radio filters of every phone, and in deep ultraviolet lamps that
kill germs.

**The missing piece: doping.** Silicon atoms in it hold their electrons with about 0.25
eV or more, and holes are nearly impossible. Good wafers exist, but are small.

## The pattern

| | Gap | Wafer | n-type | p-type | Heat |
|---|---:|---|---|---|---|
| Silicon | 1.1 | excellent | yes | yes | good |
| SiC | 3.3 | good | yes | yes | very good |
| GaN | 3.4 | on others | yes | poor | good |
| Ga₂O₃ | 4.8 | good | yes | no | bad |
| Diamond | 5.5 | tiny | hardly | poor | best |
| AlN | 6.1 | small | poor | no | good |

As the gap widens, doping gets harder, first on one side and then on both. This is no
accident. A wide gap means that carriers are held tightly, by atoms and by dopants
alike. Beyond some point, the perfect semiconductor is an insulator.

> **For synthesis:** none of these will carry general logic. They matter to it in two
> ways: they bring in the power, and take away the heat. Both limit how much of a chip
> can be [switched on at once](transistors.md#scaling-and-how-it-ended).

## Check yourself

<details>
<summary>Estimate how tightly diamond would hold a donor with an effective mass of 0.4.</summary>

13.6 × 0.4 / 5.7² = 0.17 eV. The real value for phosphorus, 0.57, is much larger, as the
electron sits so close to its atom that the picture of a smooth crystal fails. The trend
is right.

</details>

<details>
<summary>Gallium oxide wins over GaN in Baliga's figure. What does the figure leave out?</summary>

Heat, holes, and the fact that its critical field is still partly an estimate.

</details>

**Read more:** [[Tsa18]](bibliography.md#tsa18); [[Pea18]](bibliography.md#pea18);
[[WB08]](bibliography.md#wb08).
