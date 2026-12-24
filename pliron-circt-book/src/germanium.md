# Germanium and silicon-germanium

The first transistor was germanium. Its electrons are almost three times as fast as
silicon's, and its holes four times. Then it lost everything to silicon in about ten
years, and now it is coming back, a few per cent at a time.

## Why it lost

- **The gap, 0.66 eV.** Heat makes a thousand times more carriers than in silicon. A
  germanium transistor leaks at room temperature and fails near 75 °C.
- **The oxide.** Germanium dioxide dissolves in water. In a factory where each step ends
  with a wash, that is fatal.
- **The price.** It is a rare by-product of zinc and coal.

## Why it returned

Silicon and germanium have the same crystal, and mix in any proportion. The atoms of
germanium are 4% larger, and that gives three tools in one alloy, **SiGe**:

1. **Strain.** SiGe in the source and drain [squeezes a silicon
   channel](silicon.md#strain-a-better-material-without-changing-it), and the holes
   speed up.
2. **A channel** for holes. A thin SiGe layer on silicon is squeezed itself. Modern
   p-channel fins often contain some germanium.
3. **A bipolar transistor with a sloping base.** The more germanium, the smaller the
   gap. Let its share rise through the base of the transistor, and the slope of the band
   acts as a field that carries electrons across. Such **heterojunction bipolar
   transistors** reach cut-off frequencies of several hundred gigahertz, on an ordinary
   silicon wafer, next to CMOS. Car radar and fast optical links use them.

And it has a fourth use. Germanium absorbs infrared light of 1550 nm, for which silicon
is transparent. The light detector of a silicon [photonic
chip](photonics.md#photonics-in-silicon) is a patch of germanium.

SiGe also serves as a *sacrifice*. A nanosheet transistor begins as a stack of silicon
and SiGe layers. Then an acid that attacks only SiGe removes those, and sheets of
silicon hang free, ready to be wrapped by the gate.

## Could germanium replace silicon in the channel?

For the p-channel, it is the best candidate of all: no common semiconductor has faster
holes. A thin layer of hafnium or aluminium oxide has solved much of the insulator
problem. Leakage due to the small gap remains, and it gets worse at the drain, where a
strong field lets electrons tunnel through the gap. Pillarisetty's review weighs this up
[[Pil11]](bibliography.md#pil11). At a supply of about 0.5 V it could pay.

The natural partner for germanium holes would be the fast electrons of a [III–V
material](iii-v.md). Two foreign crystals on one silicon wafer, though, is twice the
trouble.

> **For synthesis:** nothing changes in the algebra. In the library, the p-channel gets
> stronger. If it became stronger than the n-channel, NOR would overtake NAND.

## Light, in a moment

Germanium's gap is indirect, but only just: the direct one is 0.14 eV higher. Strain it,
or add tin, and the order turns round. Lasers of germanium-tin have been shown. A lamp
that fits in a silicon factory is a prize worth much research.

## Check yourself

<details>
<summary>Why does cooling suit germanium especially well?</summary>

Its main fault is carriers made by heat, and they fall exponentially with temperature.
The high mobility rises further. At 77 K the leakage argument is gone.

</details>

**Read more:** [[Pil11]](bibliography.md#pil11); [[Lee05]](bibliography.md#lee05).
