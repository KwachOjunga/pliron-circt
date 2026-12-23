# A map of the code

pliron-circt is written in Rust. This is where to find the things in this book.

| Folder | Content | Chapter |
|---|---|---|
| `v-parser/src/` | The importer | [Reading Verilog](importer.md) |
| `src/hw/` | Modules, instances, types | [Structure](hw.md) |
| `src/comb/` | Word logic, and how to evaluate it | [Logic](comb.md) |
| `src/seq/` | Registers, clocks, memories | [State](seq.md) |
| `src/synth/` | AND-inverter graphs, lowering, AIGER | [Synthesis](synth.md) |
| `src/netlist/` | Cell libraries and mapped netlists | [Real cells](netlist.md) |
| `src/sv/` | Writing SystemVerilog | below |
| `tools/irsim/` | The simulator, and gates G1 and G2 | [Simulation](simulation.md) |
| `designs/` | The reference designs R1 to R5 | [A processor](processor.md) |
| `flow/` | The exact versions of the outside tools | [Run it yourself](hands-on.md) |
| `fuzz/` | Tests with random input | [Proof](equivalence.md) |
| `docs/` | The precise specification of each dialect | |
| `issues/` | The plan, one file per step | [What works today](status.md) |

## How a dialect folder is laid out

Most have the same files:

- `ops.rs`: the operations and their verifiers;
- `types.rs` and `attributes.rs`: types, and the constant facts attached to
  operations;
- files for the passes, named after what they do;
- tests next to the code.

## The sv dialect

One dialect has had no chapter: `sv`. It goes the other way, from the IR *back* to
SystemVerilog text, so that other tools can read a design. Its operations look like
the text they stand for, such as `sv.always_ff`. It covers a part of the design
language only, and is not on the road to GDSII.

## How to read the specifications

This book explains. The files in
[`docs/`](https://github.com/KwachOjunga/pliron-circt/tree/main/docs) *define*. If
the two disagree, `docs/` is right and the book has a bug. They all answer the same
questions, in much the same order: what does it mean, what state is there, when does it
act, what is illegal, and what may a pass change?

Those questions are laid down in `AGENTS.md`, together with a list of typical mistakes.
It is worth reading for anyone who designs an IR.
