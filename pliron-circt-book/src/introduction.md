# Introduction

Every computer chip begins as text. An engineer writes a description such as
"on each clock tick, add one to this number", and some months later there is a
piece of silicon that does it. Between the two stands a chain of programs that
turn the text into transistors.

**pliron-circt** is a part of that chain. It reads a hardware description
written in Verilog, turns it into progressively simpler forms, and ends with a
list of real, manufacturable logic cells. It is a *compiler*, but its output is
a circuit rather than a program.

This book explains what pliron-circt does and why. It assumes you know nothing
about hardware. If you have written a little code in any language, that is
enough.

## How the book is built

The book follows **one small design**, a counter, from its source text to
real cells:

| Stage | What the counter looks like | Chapter |
|---|---|---|
| Verilog | 12 lines of text | [Describing hardware in Verilog](verilog.md) |
| `hw`, `comb`, `seq` | one register, an adder, a multiplexer, a comparison | [Reading Verilog](importer.md) |
| `synth` | 25 two-input AND nodes and 4 register bits | [Synthesis](synth.md) |
| sky130 cells | 17 cells of a real manufacturing process, plus the registers | [Real cells](netlist.md) |

The listings of these stages are the actual output of the tools, not
drawings. A script in the repository, `pliron-circt-book/listings.sh`, writes
them again.

Later, the [processor chapter](processor.md) applies everything to a piece of
a RISC-V processor.

The second half of the book widens the view. A netlist is made of *something*,
and it is made for *some machine*. Both change what a good result is.

| Part | Question | Starts at |
|---|---|---|
| VI: From electrons to switches | Why does a transistor work, from first principles? | [Charge, voltage and current](electronics.md) |
| VII: What to build it from | Why silicon, and why gallium nitride, silicon carbide, superconductors, light, ...? | [Silicon](silicon.md) |
| VIII: Synthesis for every kind of machine | What changes for processors, FPGAs, GPUs and accelerators? | [What does "better" mean?](cost.md) |
| IX: Memory, and logic in memory | How does a memory work, why does it forget, how can reading do harm, and how can it compute? | [A grid of bits](memory-arrays.md) |

These parts describe the field, not pliron-circt, which has one target today: cells
of silicon. Where the compiler could take part, a box or a sentence says so.

## How to read it

- **New to hardware:** read from the start. Part I needs no background.
- **You know digital logic:** skim Part I, but read
  [Compilers, IR and pliron](compilers.md). Then read Part II.
- **You know compilers:** start with [Memory, clocks and
  resets](sequential.md), which is where hardware differs most from software.
- **You want to know about materials:** start with [Charge, voltage and
  current](electronics.md). Parts VI and VII need nothing from the parts before,
  apart from [gates](bits-and-gates.md).
- **You design accelerators:** read [Synthesis](synth.md), then Part VIII.
- **You want to understand memory, RowHammer, or computing in memory:** start
  with [A grid of bits](memory-arrays.md). Part IX needs only
  [gates](bits-and-gates.md), [registers](sequential.md) and [Charge, voltage
  and current](electronics.md).
- **You want to run things:** go to [Run it yourself](hands-on.md).

Most chapters end with questions. Try them before you open the answers.

## Marks used in this book

> **Not built yet.** A box like this marks a part of the flow that is planned
> but does not exist in pliron-circt today.

The project is young, and this book does not hide it. The chapter [What works
today](status.md) has the full list.

References such as [[HH]](bibliography.md#hh) point to the
[bibliography](bibliography.md). They are standard textbooks and original
papers, and they go much further than this book does.
