# Nanotubes and materials one atom thick

A [short channel must be a thin one](transistors.md#short-channels-and-new-shapes).
Silicon below about 3 nm gets worse, because its surface is a cut through bonds, and
electrons scatter on the scars. What if a material has *no bonds to cut*?

## Layered crystals

Graphite is a stack of sheets. Within a sheet, each carbon atom has strong bonds to
three neighbours. Between sheets there is only a weak attraction. In 2004, Novoselov,
Geim and others peeled off a single sheet with sticky tape and measured it
[[Nov04]](bibliography.md#nov04). That is **graphene**.

Its mobility is enormous, and it fails the first requirement for logic. **Graphene has
no gap.** Its bands touch at a point, so it cannot be switched off. An on/off ratio of
about 10 is useless for a gate. Graphene is a fine conductor, sensor and heat spreader,
but it is not a transistor for logic.

Other layered crystals do have a gap. Molybdenum disulphide, **MoS₂**, is a layer of
molybdenum between two of sulphur, 0.65 nm thick, with a gap of about 1.8 eV. In 2011 a
transistor made of one layer reached an on/off ratio of 10⁸
[[Rad11]](bibliography.md#rad11). Tungsten diselenide, **WSe₂**, can conduct with holes.
So both kinds exist.

## What a perfect surface costs

The surface that has no open bonds is ideal for the channel, and terrible for everything
else:

- **Contacts.** Metal does not bond to it either. The resistance between metal and layer
  can exceed that of the channel. Semimetals such as bismuth have improved this greatly.
- **Insulator.** The usual method for hafnium oxide needs open bonds to start on.
- **Doping.** Replacing an atom in a layer of three atoms disturbs everything. One dopes
  from outside, by charges nearby.
- **Growth.** The best layers grow at 700 °C or more, on sapphire, and must then be
  moved to another wafer without a wrinkle.

And the mobility is moderate: some tens of cm²/Vs, up to about 100 or 200 in good
samples. The case for MoS₂ is not speed. It is that this mobility *stays* when the
channel is one molecule thick and the gate only a few nanometres long. Liu and others
weigh the evidence [[Liu21]](bibliography.md#liu21).

## Carbon nanotubes

Roll a strip of graphene into a tube 1 to 2 nm wide. An electron wave must now fit round
the circumference, so only certain waves are allowed, just as [only certain
energies](solids.md#two-rules-about-electrons) are in an atom. Depending on how the
strip is rolled, about two thirds of all tubes have a gap, of around 0.5 to 1 eV. One
third are metals.

A semiconducting tube is a splendid channel. Electrons and holes are equally fast, and
often cross it without a single collision. But:

- **Metallic tubes are short circuits.** You need fewer than one in a million or so.
- **Tubes must be placed** side by side, a few nanometres apart, all in one direction.

### An answer from logic design

Hills and others at MIT built a 16-bit processor with the RISC-V instruction set from
more than 14,000 nanotube transistors in 2019 [[Hil19]](bibliography.md#hil19). One of
the ideas that made it possible belongs in this book.

They found that metallic tubes do not harm all gates alike. Some *combinations* of gates
are very sensitive to them (the first with a bad high level driving a second that needs
a good one), and others hardly. So they gave the synthesis tool the list of bad pairs,
and had it avoid them. The requirement on the purity of the tubes fell by about four
powers of ten. The function was the same, the material was the same. **A constraint in
logic synthesis replaced years of chemistry.**

## Processors of a single layer

In 2025, Ao and others reported a 32-bit RISC-V processor of 5,900 MoS₂ transistors,
together with a library of 25 standard cells [[Ao25]](bibliography.md#ao25). It works at
kilohertz, and adds one bit at a time. In the same year, Ghosh and others built a
complementary computer, with MoS₂ for electrons and WSe₂ for holes, whose processor
knows a single instruction [[Gho25]](bibliography.md#gho25).

They are about where silicon was around 1971. Look at the choices of these designers, as
they are those of any immature technology:

- **Bit-serial arithmetic.** A 32-bit addition takes 32 cycles and one full adder. When
  a transistor is precious and time is not, that is right.
- **Few cells, characterized well**, rather than many.
- **A very small instruction set.**

> **For synthesis:** the flow was standard: Verilog, a Liberty file for 25 cells, and a
> mapper. This is the strongest argument for the [structure of this
> compiler](netlist.md). Everything up to the AIG is untouched by the material. A new
> material needs a library, a cost, and sometimes a list of forbidden patterns.

## Where it will come first

Probably not in the main layer of transistors. These materials can be laid on at low
temperature, *on top of* finished silicon, between the wires. Power switches, memory
selectors and repeaters could move up there and free the floor below.

## Check yourself

<details>
<summary>Why does a gapless material make a bad transistor, but a good wire?</summary>

A switch must have a state without carriers at the operating energy, which needs a gap.
A wire must never lack carriers.

</details>

<details>
<summary>How many cycles does a bit-serial 32-bit processor need for an XOR of two words?</summary>

32, one for each bit, but with a single XOR gate.

</details>

**Read more:** [[Liu21]](bibliography.md#liu21); [[Hil19]](bibliography.md#hil19);
[[Ao25]](bibliography.md#ao25).
