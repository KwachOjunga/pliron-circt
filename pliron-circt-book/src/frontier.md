# Open questions

A book on logic synthesis could end with a list of solved problems. This one ends with
the others. If you look for a project, a thesis or a contribution to pliron-circt, take
one of these.

## What the tour has shown

We went from the electron to the accelerator, and through a dozen materials. One picture
remains:

```text
        what it computes                          one, always the same
   -------------------------------------------------------------------
        primitive    AND, XOR, majority, LUT, NOR
        cost         area, delay, energy, balance, steps, wear
        result       a netlist, a configuration, a program
   -------------------------------------------------------------------
        substrate    silicon, GaN, flux quanta, memory rows, ...
```

Everything above the first line can be shared by all. Everything below the second is
given by nature and by the factory. **Synthesis is the layer in between**, and it is
only as good as its knowledge of both sides.

| Machine or material | Primitive | Cost that is special to it | Result |
|---|---|---|---|
| CMOS cells | AND, then library cells | delay with wires, leakage | netlist |
| [n-only logic](gan-logic.md) | NOR | number of gates | netlist |
| [FPGA](fpga.md) | any function of 6 inputs | cuts, depth in LUTs | configuration |
| [RSFQ](superconducting.md) | AND, OR, XOR, all clocked | balancing, splitters | netlist |
| [AQFP, spin](new-switches.md) | majority | the same, and phases | netlist |
| [SRAM, DRAM, resistive](logic-in-memory.md) | NOR, majority | steps, copies, live values, wear | program |
| [Accelerator](accelerators.md) | multiply and add | movement of data | array and schedule |

## Problems without a good answer

**Synthesis that knows the wires.** Wires decide the delay, and their length is known
only after placement. Tools go back and forth. Can logic and position be optimized as
*one* problem, for blocks of useful size?

**One compiler for many primitives.** Today an AIG tool, an MIG tool and a LUT mapper
are different programs. Could one graph hold several forms of the same function side by
side, and choose late? So-called *choice nodes* and *e-graphs* point this way. The
trouble is their size.

**When to lower.** Keep `add` as long as possible, says this book. But some of the best
savings lie *across* the boundary of an adder. How does one keep the word and see the
bits?

**Costs that can be learned.** A model trained on finished layouts can guess the delay
of a circuit from its graph. How do we know when it is wrong? The [proof of
equivalence](equivalence.md) protects the function, so a bad guess costs quality and
never correctness. That makes synthesis one of the safest places to use machine
learning.

**From the compiler to the device.** The [nanotube
processor](thin-materials.md#an-answer-from-logic-design) relaxed a demand on the
material by a factor of 10,000, through a rule in the mapper. Where else is a "problem
of physics" cheaper to solve in the compiler?

**A dialect for logic in memory.** What are the right operations, if a value has a place
and a read may destroy it? How does one express the same algorithm for SRAM, DRAM and
RRAM, and lower it late? [A sketch for DRAM](pim-pliron.md#2-a-dialect-for-programs) is
a start.

**Proofs beyond Boolean logic.** What does "equal" mean for an analog array, or for a
circuit whose gates fail once in 10⁹ times? One would like to prove a bound: *the result
differs by at most this much, with at least this probability*.

**Heat as a resource.** Three-dimensional chips and dark silicon make temperature a
constraint. No common synthesis tool can take "at most this much power in this square
millimetre" as an input.

**Open data for other substrates.** SKY130 made this project possible. There is hardly
an open, complete kit for GaN logic, for IGZO or for superconducting circuits. A
simplified library in the Liberty format, honest about its assumptions, would let anyone
experiment.

## A first step for you

Take the last one. Write a small Liberty file for [n-only GaN
logic](gan-logic.md#what-changes-for-a-synthesis-tool): an inverter, NORs with two to
four inputs, and a flip-flop made of them. Use as the area of each cell the number of
its loads, which is 1 for each gate. Give this file to ABC, together with the [counter's
AIG](synth.md#leaving-the-building-aiger), as in [Run it yourself](hands-on.md). Compare
the result with the [sky130 version](netlist.md#technology-mapping). You will have
targeted a new substrate, and changed no line of the compiler.

## Check yourself

<details>
<summary>Before you try it: how many cells of which kinds would you expect for <code>wrap</code>, the AND of <code>en</code> and four bits?</summary>

By De Morgan it is a NOR of five inverted inputs. With at most four inputs per NOR: five
inverters, a NOR4, one more inverter and a NOR2. If the flip-flops also provide inverted
outputs, as flip-flops made of NORs do, four of the inverters go away. That is the
*phase assignment* problem, in the small.

</details>

**Read more:** [[Tes19]](bibliography.md#tes19) and [[Mis06]](bibliography.md#mis06) for
logic synthesis; [[Mut19]](bibliography.md#mut19) for memory;
[[Hor14]](bibliography.md#hor14) for the reason behind it all.
