# Light

Light carries nearly all the world's data over long distances, and does nearly none of
its logic. Both facts follow from one property.

## The property

**Photons do not feel each other.** They have no charge. Two beams cross without
noticing. So:

- a signal of light does not charge a wire, does not disturb its neighbour, and hardly
  weakens over a kilometre of fibre. Many colours share a path;
- one signal of light can hardly *control* another. Logic is control. A [good
  switch](transistors.md#what-a-logic-switch-must-do) needs gain and a restored level,
  and light offers neither without help from matter.

Miller has laid out these arguments with numbers [[Mil17]](bibliography.md#mil17).

Hence the rule of thumb: **light for moving, electrons for deciding**. The question is
at which distance to change over.

## Where the change-over lies

An electrical wire costs C × V² for each bit, and C grows with its length. Off the chip,
one drives a line with losses that rise with frequency. A beam of light costs a fixed
amount, for the lamp, the modulator and the detector, *whatever the distance*. So there
is a break-even length. For decades it was kilometres. Then it was between buildings,
then between racks. Now it is arriving at the edge of the package.

This is **co-packaged optics**: the light starts next to the chip instead of at the
front of the box, so that the fast electrical signal has only millimetres to go.
Switches for data centres of this kind are [offered by several
makers](https://nvidia.com/en-us/networking/products/silicon-photonics).

## Photonics in silicon

Silicon [does not shine](solids.md#light-direct-and-indirect-gaps), but it is
transparent for infrared light of more than 1100 nm. And light stays in a material with
a high refractive index surrounded by one with a low index, as it does in a glass fibre.
Silicon has an index of 3.5, and its oxide 1.45. That is a large contrast, so a strip of
silicon of 450 × 220 nm guides light round tight bends. An ordinary [SOI
wafer](silicon.md#bulk-and-soi) is all one needs.

| Part | How |
|---|---|
| Guide | a strip of silicon in oxide |
| Modulator | change the number of carriers in the silicon, which changes its index a little [[SB87]](bibliography.md#sb87) |
| Detector | [germanium](germanium.md) |
| Lamp | indium phosphide, bonded on or beside the chip |

How big is a modulator? A change of the index by 10⁻⁴ must add up to half a wavelength:

```text
length = wavelength / (2 × change of index) = 1.55 µm / (2 × 10⁻⁴) ≈ 8 mm
```

Millimetres, beside transistors of nanometres. A ring, in which the light goes round
many times, brings it down to some micrometres. But a ring works at one exact colour, so
it must be kept at a steady temperature.

There is a deeper limit: the wavelength itself. In silicon it is 1550 / 3.5 = 440 nm. No
part made for this light can be much smaller. **A photonic circuit has thousands of
parts where an electronic one has thousands of millions.** That alone settles whether a
processor could be optical.

## Computing with light, after all

There is one operation that light does by nature: *adding up, with weights*. Two beams
that meet in a coupler mix in fixed proportions. A mesh of such couplers, with
adjustable delays between them, multiplies a list of numbers (the brightness and phase
of the inputs) by a matrix. It does so in the time that light takes to pass through, and
the mesh itself uses hardly any energy. Shen and others showed a small neural network
this way in 2017 [[She17]](bibliography.md#she17).

Before you order one, do the full account:

- Numbers enter and leave through converters, and these cost far more than the light in
  between.
- The result is *analog*. Eight bits of accuracy are hard.
- Between two matrix steps a neural network needs a non-linear function. That means
  going back to electrons.
- A matrix of 64 × 64 takes thousands of parts of tens of micrometres each.

It is the same trade as in [analog computing within a memory](analog-memory.md), where
we do the calculation properly.

> **For synthesis:** a mesh of couplers has its own compiler. It splits a matrix into
> rotations of two rows each, one for each coupler. This is a decomposition in linear
> algebra, not Boolean. But the flow has a familiar shape: a description, a normal form,
> a mapping to parts, and a check that the result equals the original. For ordinary
> digital designs, light matters to synthesis in another way. It makes *far away* cheap,
> and so changes how a large system is best cut into chips.

## Check yourself

<details>
<summary>Why can a silicon chip guide light of 1550 nm but not detect it?</summary>

The photon's energy is 0.8 eV, less than silicon's gap of 1.12 eV. It cannot lift an
electron, so it is not absorbed. Germanium has a gap of 0.66 eV and can absorb it.

</details>

<details>
<summary>Ten colours, each with 100 Gb/s, share a guide. What is the equivalent with wires?</summary>

Ten wires of 100 Gb/s each, and each would need shielding from the others.

</details>

**Read more:** [[Mil17]](bibliography.md#mil17); [[SB87]](bibliography.md#sb87);
[[She17]](bibliography.md#she17).
