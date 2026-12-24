# Crystals, and how to grow them

The last chapter spoke of perfect crystals. Real ones have to be made. In practice the
question "which material is best?" is decided less often by its electrons than by three
plainer ones. Can you grow it without defects? Can you make a good insulator on it? Can
you afford a wafer of it?

## Bonds

Atoms with four outer electrons, or pairs of atoms with eight between them, form four
bonds each, in the directions of the corners of a tetrahedron. Nearly every
semiconductor in this book is built this way:

| Group | Examples | Outer electrons |
|---|---|---|
| IV | silicon, germanium, diamond, silicon carbide | 4 + 4 |
| III–V | gallium arsenide, indium phosphide, gallium nitride | 3 + 5 |

Two trends follow from the bonds alone:

- **Short bonds are strong bonds, and strong bonds mean a wide gap.** An electron that
  is hard to tear out of a bond is an electron that is hard to lift into the conduction
  band. Going from germanium to silicon to diamond, the atoms get smaller, the bonds
  shorter, and the gap grows from 0.66 to 1.12 to 5.5 eV.
- **Strong bonds and light atoms carry heat well.** Heat in these crystals travels as
  vibration, that is, as sound. A stiff and light lattice carries sound fast. Diamond
  conducts heat more than ten times better than silicon.

A wide gap, a strong field, a high melting point and hardness are therefore not a lucky
combination. They are one property, seen four times. So is the price: what is hard to
break is also hard to melt, cut, polish and dope.

## Polar bonds

In gallium nitride, nitrogen pulls the shared electrons towards itself. Every bond has a
negative end and a positive end. In the cubic crystals, such as gallium arsenide, the
four bonds of an atom point in balanced directions and cancel. The usual crystal of
gallium nitride is hexagonal (**wurtzite**), and in it one direction is special, so they
do not quite cancel. The whole crystal has a built-in electric **polarization**. This
looks like a detail. It is the reason why gallium nitride transistors exist, as its
chapter will show.

## Growing a silicon crystal

1. Sand (silicon dioxide) and carbon are heated in an arc furnace, which leaves crude
   silicon.
2. It is turned into a liquid or gas, distilled, and turned back into solid silicon,
   with less than about one foreign atom in 10⁹.
3. The pure silicon is melted at 1414 °C. A small seed crystal touches the surface and
   is pulled up slowly while turning. The melt freezes on to it, atom by atom, in the
   seed's order. This is the **Czochralski** method. The result is a single crystal of
   300 mm across and up to a couple of metres long.
4. It is sawn into **wafers**, and these are polished until they are flat to about an
   atom's height over small distances.

Such a crystal has almost no **dislocations**, which are lines where the rows of atoms
do not match up. Remember this as "zero", for comparison with what follows.

## When there is no melt to pull from

Step 3 needs a material that melts at a manageable temperature and pressure.

- **Silicon carbide** does not melt at any practical pressure. It turns straight into
  vapour. So it is grown from vapour, above 2000 °C, less than a millimetre per hour,
  and the crystal is short.
- **Gallium nitride** falls apart into gallium metal and nitrogen gas long before it
  melts. Large crystals of it are rare and expensive.
- **Gallium oxide** *can* be pulled from a melt, which is the main reason for the
  interest in it.

## Epitaxy: one crystal on another

If you cannot make a wafer of a material, grow a thin layer of it on a wafer of another.
Growing a crystal on a crystal, so that the lower one tells the atoms of the upper one
where to sit, is **epitaxy**. The usual method for III–V materials is **MOCVD**: gases
that carry the elements flow over a hot wafer, split, and leave the wanted atoms behind.

Now two kinds of mismatch matter.

**Lattice mismatch.** The atoms of the two crystals have different spacing. A thin layer
stretches or squeezes to fit, and is **strained**. The strain stores energy, and the
energy grows with the thickness. Beyond a **critical thickness** it is cheaper to break
rows of bonds. Dislocations appear.

| Gallium nitride on | Mismatch |
|---|---:|
| silicon carbide | +3.5% |
| aluminium nitride | +2.5% |
| sapphire | +16% |
| silicon | −17% |

One row of atoms too many in every six is a brutal misfit. The result is some 10⁸ to 10⁹
dislocations per square centimetre, where a silicon wafer has practically none.

**Thermal mismatch.** Epitaxy is done hot. On cooling, the two crystals shrink by
different amounts. Gallium nitride shrinks more than silicon, by about 0.3% from 1050
°C. The layer is pulled apart until it cracks, or bends the whole wafer into a bowl. The
remedy is to grow *squeezed* layers in between, so that cooling only relaxes them.

Strain is not always an enemy. Used on purpose, it changes the bands, and so the
mobility. Every advanced silicon chip uses it.

## The insulator, silicon's lucky gift

Heat silicon in oxygen, and it grows a skin of silicon dioxide: smooth, tight, with a
gap of 9 eV, and with almost every bond at the boundary satisfied. A bond left open at
the surface is a **trap** that catches carriers. At a silicon surface treated well, only
about one atom in 100,000 is a trap.

Germanium was used first, and its electrons and holes are faster. But its oxide
dissolves in water. Gallium arsenide's electrons are six times faster, and its oxides
are full of traps. Silicon won with neither the best speed nor the best gap. **It won
because of its oxide**, because its crystals are nearly perfect, and because it is made
from sand.

This is a lesson for each new material in the next part. Ask about the boundaries, not
only about the bulk.

## Making structures

A chip is built up in layers, and each goes through the same circle:

| Step | What happens |
|---|---|
| Deposit | cover the wafer with a film |
| Expose | project a pattern through a mask on to a light-sensitive layer (**lithography**) |
| Etch | remove the film where the pattern says so |
| Implant | shoot dopants into the open places |
| Anneal | heat, to repair the crystal and activate the dopants |
| Polish | make it flat again for the next layer |

After hundreds of such steps, transistors lie at the bottom and ten or more layers of
wiring above them. Every material that wants to share this factory must survive it, and
must not poison it. Gallium, for example, is a dopant in silicon, so a silicon factory
is careful about letting it in.

## Yield, or why size is money

Suppose there are D fatal defects per square centimetre, scattered at random. The chance
that a chip of area A has none is

```text
yield = exp( −D × A )
```

With D = 0.1, a chip of 1 cm² survives 90% of the time, and one of 8 cm² only 45%. The
exponent punishes large chips and defective materials. It explains why a new material
starts with small devices, and why the industry has begun to build large systems from
several small [**chiplets**](packaging.md).

## Check yourself

<details>
<summary>Why is a wide-gap semiconductor usually expensive?</summary>

The same strong bonds that give the wide gap make it hard to melt, to grow, to cut and
to dope.

</details>

<details>
<summary>A 20 nm layer is grown on a slightly mismatched crystal without defects. Why may a 2 µm layer fail?</summary>

The energy of the strain grows with thickness. Beyond the critical thickness,
dislocations cost less than staying strained.

</details>

**Read more:** [[Sze]](bibliography.md#sze); [[Lee05]](bibliography.md#lee05) on what
strain does to silicon and germanium.
