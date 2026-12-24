# The big picture: from text to chip

## What a chip is

A digital chip is a very large number of **transistors**: tiny switches,
controlled by electricity rather than by a finger. A few transistors make a
**gate**, which computes a small function such as "are both of my inputs on?".
Gates are combined into adders, memories and, eventually, processors.

A small modern chip has millions of gates. Nobody places them by hand. People
describe *what* the circuit should do, and programs work out *how*.

## The steps

<figure>
{{#include figures/flow.svg}}
<figcaption>The flow. Solid boxes exist in pliron-circt today.</figcaption>
</figure>

1. **Describe.** An engineer writes the behaviour in a hardware description
   language such as Verilog. This level is called **RTL**, *register-transfer
   level*: it says what is stored in registers, and what is computed between
   them.
2. **Import.** The compiler reads the text and builds a precise model of it:
   registers, additions, comparisons, selections.
3. **Synthesize.** Each operation is broken down into tiny logic functions.
   An addition of two 32-bit numbers becomes a few hundred of them.
4. **Map.** A factory does not offer "an AND of any size you like". It offers
   a catalogue of ready-made **standard cells**. Mapping covers the tiny
   functions with cells from that catalogue. The result is a **netlist**: a
   list of cells and the wires between them.
5. **Place and route.** Each cell gets a position on the chip, and each wire
   gets a path in metal.
6. **Sign off and make.** The finished drawing is a file in the **GDSII**
   format, a list of polygons for each layer. The factory makes the chip from
   it.

Steps 2 to 4 together are usually called **logic synthesis**. De Micheli's
book [[DM]](bibliography.md#dm) is the classic full treatment, and Weste and
Harris [[WH]](bibliography.md#wh) cover the whole road down to transistors.

## Which steps does pliron-circt do?

| Step | Who does it |
|---|---|
| Import | pliron-circt (`v-parser`) |
| Synthesize | pliron-circt (`synth` dialect) |
| Map | pliron-circt describes cells and netlists. Choosing the cells is to be done by the program ABC, and that link is not built yet |
| Place and route | OpenROAD, planned |
| Sign-off checks | KLayout, Magic, Netgen, planned |

## Why so many steps?

Why not go from Verilog to polygons at once? For the same reason that a house
is not built directly from a wish list. Each level answers a different
question, and each has information that the next one does not:

- At the level of Verilog, "this is an addition" is visible. That is the
  moment to choose between a small slow adder and a large fast one.
- At the level of tiny functions, "this is an addition" is gone, but two
  unrelated parts that compute the same thing can now be recognized as equal,
  and shared.
- At the level of cells, area and delay are real numbers. They come from the
  physics of the material, which [Part VI](electronics.md) explains.

Going down a level is called **lowering**. Lowering throws information away,
so the order matters: do everything that needs a piece of information
*before* you lose it. You will see this idea in nearly every chapter.

## A warning about thinking in software

A program is a list of steps that one processor carries out one after the
other. A circuit has no steps. **Every part of it works at the same time, all
the time.** When you see three lines of Verilog, do not imagine a machine that
reads line one, then line two. Imagine three pieces of electronics on a table,
all switched on.

## Check yourself

<details>
<summary>Why can a chip designer not simply ask the factory for a gate with 37 inputs?</summary>

The factory (through the maker of the cell library) offers a fixed catalogue
of cells that have been designed and measured. A 37-input function must be
built from several of them. Finding a good way to do so is *mapping*.

</details>

<details>
<summary>What is lost when an addition is lowered to small logic functions?</summary>

The knowledge that it *was* an addition. After that it is much harder to
replace a slow adder with a fast one, so that choice must be made first.

</details>

**Read more:** [[HH]](bibliography.md#hh) chapter 1; [[WH]](bibliography.md#wh); [[DM]](bibliography.md#dm).
