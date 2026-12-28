# pliron-circt

Hardware dialect ecosystem retaining parity with LLVM CIRCT / MLIR IR.

## Dialect Ecosystem Overview

A list of currently supported dialects and their equivalent in the upstream CIRCT / MLIR ecosystem.

| Dialect | Abstraction Level | Semantics & Contract | Parity Target |
| :--- | :--- | :--- | :--- |
| **`hw`** | **Structural Netlist & Modules** | Module hierarchy, ports, instances, packed arrays, records, wires, and bit-level slicing | **CIRCT `hw` Dialect** |
| **`comb`** | Pure Combinational Gates | Combinational logic functions, zero-latency arithmetic, muxes, bitwise reduction | CIRCT `comb` Dialect |
| **`seq`** | Sequential Storage & State | Explicit clock domains, reset priority, registers, memory banks | CIRCT `seq` Dialect |
| **`synth`** | Technology-Independent Boolean Network | And-inverter graph; pure 2-state logic, with state kept in `seq` registers | CIRCT `synth` Dialect |
| **`netlist`** | Technology-Mapped Netlist | Instances of library cells on single-bit nets; what a cell computes is in its definition | None |
| **`sv`** | SystemVerilog Procedural AST | Synthesizable emission, always blocks, non-blocking assignments | CIRCT `sv` Dialect |

New to hardware or to this project? Start with the book in
[pliron-circt-book](pliron-circt-book/README.md).

To set up a machine for work on this project, run [scripts/setup.sh](scripts/setup.sh). Where the work
stands is in [docs/status.md](docs/status.md).

To take a reference design from Verilog to a checked GDSII file with one command, see
[docs/gdsii_flow.md](docs/gdsii_flow.md).

---

Use `hw` for structural identity and hierarchy, `comb` for pure zero-cycle
functions, and `seq` for clocked state.
This division keeps enum encodings, arithmetic signedness, and reset/clock priority 
available to verification and lowering.
Lower structurally only after these semantic analyses have run.

# References

- [CIRCT website](https://circt.llvm.org)
- [CIRCT repository](https://github.com/llvm/circt)
