# What works today, and what comes next

This is the state in December 2026. The folder
[`issues/`](https://github.com/KwachOjunga/pliron-circt/tree/main/issues) has the
current plan.

| Part | State |
|---|---|
| Importing Verilog to `hw`, `comb`, `seq` | works, for a defined subset |
| Simulator and gate G1 | work |
| Lowering to a strict AIG | works |
| AIGER files | work, in both directions |
| Gate G2, proof against the source | works, for all five reference designs |
| `netlist` dialect and its checks | work |
| Reading Liberty files | works, for all 428 cells of sky130 |
| Mapping logic to cells with ABC | works, for all five reference designs |
| Mapping registers to flip-flop cells | works, for all five reference designs |
| Cells for constants, and buffers | work: all five reference designs are fully mapped |
| The Verilog netlist | works: all five reference designs pass Verilator's lint |
| Gate G3, proof of the netlist against the source | works, for all five reference designs |
| Timing constraints for place and route | work: OpenSTA reads those of all five reference designs |
| Place and route to a GDSII file | works for the five reference designs, and their timing is met in three corners |
| Gate G4, the checks of the final layout | works for the five reference designs |
| Simulation of the final layout with its real delays | works for R1 to R4 |
| A technology mapper of our own | planned |
| Larger designs, several clocks, more of SystemVerilog | planned |

In short: **from Verilog to a netlist of real cells works, and the result is proved
equal to the source. The reference designs also get a layout that meets its timing
and passes the open checks for manufacturing. No chip has been made from them.**

## Known limits

- One clock, rising edges only.
- No latches, no tri-state wires, no `inout` ports.
- No functions, structs, interfaces or packages in the Verilog.
- Memories become flip-flops. Ready-made memory blocks are not used yet.
- Timing is checked with OpenSTA in three corners, and only for the reference designs.
- There is no optimization of the AIG beyond simplifying and merging. That is left to
  ABC.

## The goal

The first goal is to take the five reference designs to GDSII files that the factory
could accept: no rule violations, a layout that matches the netlist, timing met at
every corner, and a proof that the result equals the Verilog. This is the level of a
shared trial run on an open process, not yet that of a commercial product.
