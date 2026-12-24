# Summary

[Introduction](introduction.md)

# Part I: The ideas

- [The big picture: from text to chip](big-picture.md)
- [Bits, gates and Boolean algebra](bits-and-gates.md)
- [Combinational logic](combinational.md)
- [Memory, clocks and resets](sequential.md)
- [Describing hardware in Verilog](verilog.md)
- [Compilers, IR and pliron](compilers.md)

# Part II: One design, all the way down

- [Reading Verilog: the importer](importer.md)
- [Structure: the hw dialect](hw.md)
- [Logic: the comb dialect](comb.md)
- [State: the seq dialect](seq.md)
- [Synthesis: the synth dialect](synth.md)
- [How hardware does arithmetic](arithmetic.md)
- [Real cells: Liberty and the netlist dialect](netlist.md)
- [From netlist to GDSII](physical.md)

# Part III: How do we know it is right?

- [Simulation and gate G1](simulation.md)
- [Proof and gate G2](equivalence.md)

# Part IV: A processor

- [Inside a RISC-V datapath](processor.md)

# Part V: Practice

- [Run it yourself](hands-on.md)
- [A map of the code](code-map.md)
- [What works today, and what comes next](status.md)

# Part VI: From electrons to switches

- [Charge, voltage and current](electronics.md)
- [Why some solids conduct](solids.md)
- [Crystals, and how to grow them](crystals.md)
- [Junctions and transistors](transistors.md)
- [How to judge a material](figures-of-merit.md)

# Part VII: What to build it from

- [Silicon](silicon.md)
- [Gallium nitride: the material](gan.md)
- [Gallium nitride: switches, radios and lamps](gan-devices.md)
- [Gallium nitride: can it compute?](gan-logic.md)
- [Silicon carbide](sic.md)
- [Germanium and silicon-germanium](germanium.md)
- [Gallium arsenide, indium phosphide and their family](iii-v.md)
- [Gallium oxide, diamond and aluminium nitride](ultrawide.md)
- [Nanotubes and materials one atom thick](thin-materials.md)
- [Electronics on glass and plastic](thin-film.md)
- [Superconductors](superconducting.md)
- [Light](photonics.md)
- [Switches that are not transistors as we know them](new-switches.md)
- [The other substrate: packages and stacks](packaging.md)
- [Choosing a substrate](choosing.md)

# Part VIII: Synthesis for every kind of machine

- [What does "better" mean?](cost.md)
- [General-purpose processors](cpu.md)
- [FPGAs: hardware you can rewrite](fpga.md)
- [GPUs: one instruction, many numbers](gpu.md)
- [Accelerators: no instructions at all](accelerators.md)

# Part IX: Memory, and logic in memory

- [A grid of bits](memory-arrays.md)
- [SRAM: a ring that remembers](sram.md)
- [DRAM: a bucket that leaks](dram-cell.md)
- [From the cell to the module](dram-system.md)
- [Memory forgets](dram-refresh.md)
- [RowHammer: harm by reading](rowhammer.md)
- [Other ways to keep a bit](memory.md)
- [Working with memory: what to keep in mind](memory-use.md)
- [Logic in memory](logic-in-memory.md)
  - [Computing with DRAM: the work of SAFARI](processing-in-dram.md)
  - [From papers to real chips](pim-in-practice.md)
  - [What pliron-circt can do for it](pim-pliron.md)
- [Computing with currents](analog-memory.md)

# Part X: What is left to do

- [Open questions](frontier.md)

# Reference

- [hw types and operations](reference/hw.md)
- [Glossary](glossary.md)
- [Bibliography](bibliography.md)
