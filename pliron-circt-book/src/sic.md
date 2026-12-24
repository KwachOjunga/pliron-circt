# Silicon carbide

Silicon carbide, **SiC**, is half silicon and half carbon. It is older than electronics:
it has been used as a grinding powder since the 1890s, because it is nearly as hard as
diamond. The same bonds that make it hard make it interesting here.

## From the bond to the numbers

Carbon is smaller than silicon. A bond between the two is 0.19 nm long, against 0.235 nm
for two silicon atoms. Shorter means stronger, and so:

- a gap of 3.26 eV, and a critical field about 8 times silicon's;
- heat conduction about 2.5 times silicon's, and the same as copper's;
- no melting. It becomes vapour, so crystals must be grown [from
  vapour](crystals.md#when-there-is-no-melt-to-pull-from), slowly.

One peculiarity: silicon and carbon form double layers, which can be stacked in
different orders. There are more than 200 such **polytypes**, of the same composition
but with different gaps. Electronics uses the one called 4H. A wafer that changes its
polytype half way is scrap.

## Vertical, and with its own oxide

Two features set SiC apart from [GaN](gan.md), its closest rival.

**There are real wafers of it.** The device can therefore be *vertical*: the current
enters at the top and leaves at the bottom. A higher voltage needs a thicker layer, and
not a larger area. By our
[formula](figures-of-merit.md#job-1-hold-a-high-voltage-and-conduct-well), 1200 V needs
about 10 µm. That is why SiC is chosen from about 650 V up to many thousands of volts:
in electric cars, trains, solar plants and the grid.

**Heating it in oxygen gives silicon dioxide**, the same insulator as on silicon. The
carbon should leave as gas, but some of it stays at the boundary and leaves traps, a
hundred times or more than on silicon. They catch most of the electrons in the channel.
For a long time the mobility there was less than a tenth of the crystal's. Heating in
nitrogen compounds helps a great deal, though not enough. Kimoto's review tells the
story [[Kim15]](bibliography.md#kim15). It is the clearest example of [the lesson about
boundaries](crystals.md#the-insulator-silicons-lucky-gift): a splendid crystal, held
back by its surface.

| | GaN | SiC |
|---|---|---|
| Current flows | sideways, in an electron gas | down, through the wafer |
| Best range | up to about 650 V, highest frequencies | above about 650 V, highest power |
| Mobility | 2000 | 950 in the crystal, far less in the channel |
| Heat | limited by the wafer below | excellent |
| Survives a voltage spike | not by avalanche | yes |
| Wafers | layer on silicon | its own, 150 and 200 mm |

In 2026, both
[Wolfspeed](https://www.wolfspeed.com/company/news-events/news/wolfspeed-achieves-300mm-silicon-carbide-sic-technology-breakthrough/)
and
[Infineon](https://www.electrive.com/2026/11/10/infineon-processes-sic-on-300-mm-wafers-for-the-first-time/)
showed 300 mm wafers of SiC, not yet in volume production.

SiC wafers have one more customer: they are an excellent floor for GaN radio
transistors, and are being studied as heat spreaders inside packages.

## Logic that runs on Venus

The surface of Venus has 460 °C and a pressure of 90 atmospheres. Landers have survived
there for hours, with their electronics in a cooled vessel. Use our [formula for
carriers](solids.md#heat-and-why-the-gap-is-in-an-exponent): at 500 °C silicon has over
10¹⁶ of its own per cm³, as many as many a doped region. In SiC the number is
negligible.

In 2016 Neudeck and others at NASA ran SiC circuits for weeks in a copy of that
atmosphere, without cooling and *without a package* [[Neu16]](bibliography.md#neu16).
Later chips of the same group, with [up to about 200
transistors](https://ntrs.nasa.gov/citations/20205006401), worked for more than a year
at 500 °C in air.

The choice of the transistor is instructive. It is not a MOSFET but a **JFET**, whose
gate is a p–n junction. There is no oxide, and so nothing that wears out in the heat.
The circuits use only n-channel devices, normally on, with resistors as loads. A
normally-on switch is turned off by a voltage *below* the source. So these gates need a
second, negative supply, and a level shifter at each output.

> **For synthesis:** the logic is NOT, NAND and NOR, so any AIG can be mapped to it. But
> the same warnings hold as for [GaN
> logic](gan-logic.md#what-changes-for-a-synthesis-tool): static current in every gate,
> so count gates and not switching. With 200 transistors on a chip, each AND node saved
> is worth more than any amount of speed. This is synthesis as it was in 1975, and the
> old algorithms for minimum area are in demand again.

## Check yourself

<details>
<summary>GaN has the better figure of merit. Why is a 1200 V car inverter built with SiC?</summary>

The figure is for an ideal vertical device. Affordable GaN is lateral, on silicon, so
its area grows with the voltage, its heat leaves badly, and it has no avalanche. SiC has
the wafer, so it can use its crystal fully.

</details>

<details>
<summary>What limits a SiC MOSFET of 650 V: the thick layer or the channel?</summary>

Mostly the channel. The layer is only about 5 µm thick and adds little. This is why
research concentrates on the oxide boundary, and why the gain from SiC gets larger as
the voltage rises.

</details>

**Read more:** [[Kim15]](bibliography.md#kim15); [[Neu16]](bibliography.md#neu16).
