# From Verilog to GDSII with one command

This takes a reference design from its Verilog to a layout, through every gate:

```bash
make -C designs/R1 gds
```

The result is in `out/R1`. It gets there only if every check passes, and a run that fails removes
what an older run left. `R1` can be any of `R1` to `R5`.

## What it needs

- Linux on x86_64, Rust, a C++ compiler, `make`, and Verilator 5 for gate G1.
- `docker` or `podman`, for the physical-design tools.
- About 1.3 GB for the verification tools and several GB for the image. The command downloads both
  the first time.

`FLOW_RUN` can replace the image, see [testing.md](testing.md).

## What it does

| Step | Test in `tools/irsim/tests` | Passes if |
|---|---|---|
| G1 | `g1.rs` | the imported IR does what Verilator does with the source |
| G2 | `g2.rs` | the and-inverter graph is proved equal to the source |
| Mapping | `map.rs` | the mapped netlist is proved equal to the graph |
| G3 | `g3.rs` | the written netlist is proved equal to the source |
| Constraints | `sdc.rs` | OpenSTA reads them without a message |
| Layout | `layout.rs` | place and route ends without an error, the timing is met at three corners, and the netlist of the layout is proved equal to the source |
| G4 | `layout.rs` | DRC, LVS, antennas and maximum density |
| Simulation | `layout.rs` | the layout with its delays repeats a trace of the source (R1–R4) |

G0, the verifier of the IR, runs after each pass inside these tests. [testing.md](testing.md) has the
details, and the fault that each check must find.

## What is in `out/R1`

`counter` is the top module.

| File | Content |
|---|---|
| `counter.gds` | the layout |
| `counter.v`, `counter.sdc` | the netlist and the constraints that this project writes |
| `counter.layout.v`, `.def`, `.spef` | the netlist, the placement and the wires after routing |
| `counter.layout.<corner>.sdf` | the delays at the slow and the fast corner (not for R5) |
| `proof/netlist*.aig` | the equations of the source and of `counter.v`, and what ABC says |
| `proof/layout*.aig` | the same for `counter.layout.v` |
| `reports/` | timing, DRC, LVS, antennas, density, simulation, and the metrics of place and route |
| `SHA256SUMS` | the checksums of the files at the top and of the proofs |

To check the checksums and both proofs again, with ABC alone:

```bash
make -C designs/R1 check-gds
```

This proves that two sets of equations are equal. That the equations belong to the source and to the
netlist is the work of `proof.rs` and Yosys, so for that part run the whole command.

## Reproducible

Two runs with the same commit give the same `SHA256SUMS`. The tools are pinned by checksum and the
image by the files that it is made from. The only differences between two runs were dates, so the
package sets those of the GDSII to 1970, and leaves out those of SPEF and SDF. The reports have times
and paths in them, and are not in the list.

## Known limitations

This is the first milestone: five small designs, on an open process. It is not signoff for a product.

**The design**

- **One clock**, rising edge only.
- **No latches**, tri-state wires or `inout` ports.
- **Flat hierarchy.** The layout is one block without its submodules.
- **Memories become flops.** R5 keeps its register file in about 1,000 of them. SRAM macros are
  not used.
- **A subset of SystemVerilog**, see [frontend_subset.md](frontend_subset.md).

**The mapping**

- **ABC maps the logic**, and a mapper of our own is [planned](plans/technology_mapping_workplan.md).
  ABC optimizes without knowing the wires; OpenROAD repairs the timing later.
- **Flops with an enable are not used.** An enable becomes a multiplexer in front of a flop.
- **No scan chain**, so a made chip could not be tested for faults of production.

**The checks**

- **2-state logic.** The proofs know no X. A register without a reset has any value at the start.
- **The proof of R5** is checked by ABC only. For R1–R4 the solver of Yosys has to agree.
- **Timing** is at three corners with one set of wires, without crosstalk, and without a margin for
  variation in a chip.
- **Signoff** uses the open rules and tools. A foundry checks again with its own.
- **The minimum density** is not checked, because it belongs to the chip around the block. There are no
  pads, no seal ring and no fill.
- **No chip has been made** from these layouts.
