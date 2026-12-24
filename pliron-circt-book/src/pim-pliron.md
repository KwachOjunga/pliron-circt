# What pliron-circt can do for it

The SAFARI group wants memory that computes, in systems that people can really use. [We
saw](processing-in-dram.md#what-to-take-along) that this has become largely a matter of
compilation. pliron-circt is a compiler for logic. How far does it get them, *as it is
today*? And what would its roadmap add?

This chapter answers with an experiment, and separates three things strictly: what
**exists**, what is **planned**, and what **nobody has planned yet**.

## Their steps, our stages

Put SIMDRAM's flow next to ours:

| SIMDRAM needs | In pliron-circt | State |
|---|---|---|
| a description of the operation | Verilog, read into `hw` and `comb` | exists |
| a graph of AND, OR, NOT | [the strict AIG](synth.md#the-strict-aig) in `synth` | exists |
| a graph of majorities | `synth.maj_inv` | specified, not built |
| rows for the operands, commands | | **not planned** |
| a check that the program is right | [the method of gates G2 and G3](equivalence.md#gate-g2) | exists for circuits |
| the control unit in the memory controller | Verilog to cells and layout | exists |

The first two rows are worth more than they seem. In the SIMDRAM paper, the user brings
the AND/OR/NOT form of each new operation. With pliron-circt they can write `y = a > b ?
a : b`, and the compiler makes the graph. That this graph equals the source has been
[proved for all five reference designs](equivalence.md#gate-g2).

The hand-over point is simple too. In Rust it is `synth::module_to_aig`, which turns a
module into an `Aig`: a plain list of inputs, ANDs and outputs, with no trace of the
compiler's own data structures. `Aig::write` makes an [AIGER](synth.md) file of it,
which any tool can read, in any language.

## An experiment

So let us build the missing part, small and outside of the compiler, and see what
happens. The script
[`pum.py`](https://github.com/KwachOjunga/pliron-circt/blob/main/pliron-circt-book/examples/pum.py)
has some 440 lines of Python:

```text
pum.sv ──► pliron-circt ──► AIGER ──► cuts ──► majorities ──► AAP commands
                              │                                    │
                              │                             run on formulas
                              │                                    ▼
                              └──────────► ABC: equal? ◄────── AIGER
```

You can repeat it:

```bash
cargo run -p irsim --example aiger -- max8 max8.aig pliron-circt-book/examples/pum.sv
python3 pliron-circt-book/examples/pum.py max8.aig program.aig
yosys-abc -c "cec max8.aig program.aig"
```

**From ANDs to majorities.** For each node, the script lists the [cuts](fpga.md) with up
to three inputs, and computes the function of the node over each cut as a table of 8
bits. A table made in advance says how to build a function from at most three
majorities. It has 160 of the 256 functions of three inputs. The script then covers the
graph as cheaply as it can. Here it finds the full adder with three majorities by
itself, from ANDs.

**From majorities to commands.** `maj(~a, ~b, ~c) = ~maj(a, b, c)`, so every majority
can be written with at most *one* inverted input. That suits the machine, as each triple
of rows has at most one dual-contact cell. For each majority, the script tries the four
triples and all orders, and takes the one that needs the fewest copies, given what still
lies in the compute rows.

**The proof.** This is the part to copy. Run the program not on bits, but on *formulas*:
each row holds a node of a new AIG, and each command changes rows just as the machine
would. At the end, the output rows hold formulas for what the program *really* computes.
This second AIG is made from the commands alone. ABC then compares it with the one from
pliron-circt. If the allocator overwrites a row too early, the proof fails.

The result, for operations on 8-bit numbers. ABC has proved every program equal to its
source. The last column is what the [formulas of the SIMDRAM
paper](processing-in-dram.md#an-addition-command-by-command) give for *n* = 8:

| Operation | ANDs from pliron-circt | Majorities | Our commands | SIMDRAM |
|---|---:|---:|---:|---:|
| `a > b` | 39 | 8 | **25** | 26 |
| `a > b ? a : b` | 63 | 30 | 105 | 82 |
| `a + b`, [ripple-carry](arithmetic.md) | 51 | 29 | 102 | 65 |
| `a + b`, Kogge-Stone | 79 | 67 | 227 | |
| `a == b` | 31 | 27 | 99 | 35 |
| `a * b`, lower 8 bits | 198 | 142 | 496 | |
| The whole [ALU](processor.md) of the RISC-V design R5, 32 bits | 2182 | 1931 | 6583 | |

What does this tell us?

- **It works, end to end.** The ALU is no toy. Its Verilog was written for a chip, with
  no thought of DRAM, and each of the 65,536 columns can now run its own ALU, if slowly.
- **A comparison is a chain of majorities.** 39 ANDs shrink to 8 votes, one for each
  bit. Here a simple script is as good as the published result.
- **The choice of adder counts most.** Kogge-Stone, the pride of a fast chip, needs more
  than twice the commands. pliron-circt already lets you choose (`LowerOptions`), and
  inside one subarray the *small* one wins. (Proteus spreads a number over several
  subarrays, and there fast adders pay again.)
- **The rest is worse, and for clear reasons.** In our addition, 29 commands vote, and
  *73 only copy*. And equality is a string of XORs, for which the script finds nothing
  better than three majorities each.

Does the proof really catch mistakes? We changed one row address in the middle of the
adder's program. ABC answered at once: *not equivalent*.

## What is missing, and what it would take

Three gaps separate the experiment from a tool.

### 1. Majorities in the IR

The [specification of
`synth`](https://github.com/KwachOjunga/pliron-circt/blob/main/docs/synth_dialect.md)
already describes `synth.maj_inv`: three operands, each with an inversion flag, pure,
one result. It is marked "optional, phase 2". It is a small step, because the pattern is
there in `synth.and_inv`: a verifier, an evaluator, simplification, a way back to ANDs.

The rules differ, though. `maj(x, x, y) = x` and `maj(x, ~x, y) = y` replace those for
AND. And the normal form should have *at most one inverted operand*, with the inversion
pushed to the output. In CMOS this is a matter of taste. Here it decides whether a node
fits the machine.

### 2. A dialect for programs

An AIG has no order and no places. A program has both. This calls for a new dialect. Let
us sketch it by the rules that this project sets itself for [every
dialect](compilers.md). Call it `pud`, for processing using DRAM:

```text
%s = pud.subarray {data_rows = 1006, target = @ambit}
pud.aap %s, source = b12, target = d7        // T0, T1, T2, D7 := maj(T0, T1, T2)
```

| Question | Answer |
|---|---|
| What is a row? | *storage*, and not a value. It has an identity, and its content changes |
| What does `aap` do? | reads one or three rows, and writes *all* the rows that it opens |
| What orders two commands? | their effects on rows. They are never merged or removed for looking alike |
| What does the verifier check? | rows exist; one or three open as a source; no dual-contact cell open on both sides; constant rows are not written |
| What is time? | a count of commands. Nanoseconds belong to the target |

The second and third answers matter most. Today, `synth` merges two nodes that look the
same, and drops what is unused. pliron asks each operation whether it has side effects
before it removes one, and `synth.and_inv` says no. `pud.aap` must say yes. Two equal
`aap` commands are *not* the same: between them, the rows have changed.

The `target` plays the role that a [Liberty library](netlist.md) plays for cells. It
lists which addresses open which rows, how reliable each vote is, and what a command
costs. The chips that SAFARI measured differ in all of this. One pass could then serve
Ambit's 16 addresses, an ordinary DDR4 chip with votes of 5 and up to 32 rows, or a
resistive array with NOR.

### 3. A scheduler that saves copies

The script finds the full adder with three majorities, as many as in [the program that
we searched for](processing-in-dram.md#an-addition-command-by-command). But it needs 12
commands where 8 are enough. All four extra ones are copies. It decides on one majority
at a time, and never uses an address that fills two or three rows at once.

Better tools for this are known. Search exhaustively for small pieces, as we did for the
full adder. Order the majorities so that a result is used at once. Choose the *form* of
each majority together with its rows, and not before.

**And loops.** SIMDRAM stores a program for one bit and repeats it. Our script unrolls
everything. To keep the loop, compile only the slice, here `full_adder`, and let the
carry stay in a row. The proof carries over by induction, in the way of [gate
G2](equivalence.md#what-about-registers): if the slice is right for *every* carry that
comes in, then *n* slices are right for every *n*. One small proof covers all widths.

The compiler's own limits show up too. The count of ones in a byte had to be written out
as a sum, because the importer does not read loops in processes yet (issue 046).

> **Not built yet.** Neither `synth.maj_inv` nor any dialect, pass or cost model for
> memory programs is in pliron-circt. Everything in this section is a proposal.

## What the roadmap brings

The [`issues/`](https://github.com/KwachOjunga/pliron-circt/tree/main/issues) folder has
55 numbered issues in three milestones. None of them mentions computing in memory. But
look at what *Milestone 2*, a technology mapper of our own, consists of:

| Issue | What it builds | What it means for DRAM |
|---|---|---|
| 032 (done) | truth tables, and classes of functions that are equal up to order and inversion | our table of 160 functions, done properly |
| 034 | listing cuts, quickly | the first half of our script |
| 035 | matching cuts against a library | with a library whose cells are *short sequences of majorities* |
| 036 | the smallest cover: area flow, then exact area | **the number of commands is the area** |
| 040 | several structures to choose from; cells with two outputs, such as full adders | keep both forms of an adder; one pattern gives sum and carry |

That is nearly all of the front half. Of the mapper's goals, *area* comes over directly.
*Delay*, in 037 and 038, does not: in a memory, [one gate works at a
time](logic-in-memory.md#a-synthesis-problem-of-a-new-kind). The delay is the area.

If those who write 034 to 036 keep one thing in mind, the result serves both worlds:
**let the library and the cost be parameters.** The plan has a `GateSet`, a table from
functions to matches, for just this purpose. It should not assume that a match is a cell
from a Liberty file.

Others help as well:

- **048**, optimizing words before bits. A bit-serial machine pays for every bit, so
  knowing that a number needs only 5 of 32 bits is worth more here than on a chip.
  Proteus does this while running. A compiler can do part of it beforehand.
- **045**, asking operations for their properties instead of their names. `pud.aap`
  could then take part in general analyses without changing them.
- **044**, complete rules for memories. A subarray is a memory with unusual write rules,
  and "what happens if I read and write at once" has a very peculiar answer here.
- **053**, a proof at each step of the compiler, and of each rewriting rule. The algebra
  of majority, which SIMDRAM applies greedily, is a handful of rules on three to five
  variables. Each can be proved in an instant.
- **008** and **012** remind us of the limits of today: random testing across the whole
  pipeline is planned, and memories in a design become flip-flops.

## Logic near the memory

For the [other half](pim-in-practice.md#logic-beside-the-memory) of the field, less is
missing, since ordinary logic is what pliron-circt is made for.

Take a control unit that plays µPrograms, or PiDRAM's 388 lines of Verilog, or a small
arithmetic unit for a memory bank. Today, the compiler can bring such a block, *within
its subset of Verilog and with one clock*, to a netlist of sky130 cells, and prove the
netlist equal to the source. Reference design R5, an execution unit for a RISC-V
processor, has just this character. For four of the five designs, OpenROAD then draws a
layout.

Three limits are real:

- **The process.** UPMEM's processors sit on a DRAM die, whose transistors and few metal
  layers have little in common with sky130. The Liberty reader is not tied to one
  library, but it has been tested on sky130 only. For a controller on the *processor's*
  side this does not matter.
- **Memories.** A scratchpad of 64 KB would become half a million flip-flops. Ready-made
  memory blocks have an interface in the compiler, and no more.
- **Clocks.** A memory interface runs on several. The import accepts one. Issues 043 and
  049 are about this.

And the FPGA boards of DRAM Bender and PiDRAM need [LUTs](fpga.md), which pliron-circt
does not map to at all. Its proved Verilog netlist or its AIG can be given to another
tool. That is a detour, not a feature.

## What it could give them, and what it could not

What a compiler like this has to offer the field is mostly **trust**. The authors of
Proteus, for example, tested their µPrograms "against several randomly generated data"
[[Oli25]](bibliography.md#oli25). That finds many mistakes, but not all. A formal proof
that a sequence of commands equals ten lines of Verilog costs a fraction of a second, as
we have just seen. For a new target, with new addresses and new costs, only the
description of the machine changes, and the proof stays.

It cannot help with everything:

- **A proof is about bits, not volts.** It assumes that each majority gives the right
  answer. That 5% of the cells may fail is outside its world, and must enter as a cost,
  or through a map of good columns.
- **It says nothing about disturbance.** The number of activations can be counted and
  reduced, but what the neighbours suffer is known only from measurements.
- **The rest of the system** remains: placing data in the right subarray, caches,
  turning numbers from horizontal to vertical, sharing the memory with ordinary
  programs. MIMDRAM and DaPPA begin with loops in C. pliron-circt begins with Verilog,
  one operation at a time. The two meet at the instruction.

A sensible first step is small. Build `synth.maj_inv`. Write the `pud` dialect with one
operation and one target. Lower `full_adder` to it, and make the comparison with the
source a *gate*, like G2. All that this needs from the present compiler exists.

## Check yourself

<details>
<summary>Why must the formulas for the proof come from the commands, and not from the majority graph?</summary>

Because the mistakes to be found happen after the graph: a row that is overwritten too
early, a wrong address, a lost inversion. Whoever proves the graph has proved nothing
about the program.

</details>

<details>
<summary>May a compiler remove the second of two equal <code>aap</code> commands that stand next to each other?</summary>

Sometimes, but not because they look alike. The first may have changed the rows that the
second reads. For a plain copy that is done twice, nothing has changed, and removing one
is right. That is a statement about effects, and it has to be shown.

</details>

<details>
<summary>Your new chip can vote among five rows. Which stages of the experiment change?</summary>

The description of the machine, the table of functions, and the choice of rows. The
front half, up to the AIG, and the comparison at the end remain as they are.

</details>

**Read more:** [[Haj21]](bibliography.md#haj21), with its appendices, for the flow that
we imitated; [[Soe16]](bibliography.md#soe16) for another compiler from majorities to a
memory; [what works today](status.md) for the state of pliron-circt.
