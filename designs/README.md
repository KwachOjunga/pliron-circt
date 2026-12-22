# Reference design corpus

Five small, synthesizable designs that every flow stage is measured against:
import (gate G1), synthesis (G2), mapping (G3) and physical design (G4). See
[docs/plans/gdsii_flow_workplan.md](../docs/plans/gdsii_flow_workplan.md),
section 1.

| ID | Top | Design | Exercises |
|---|---|---|---|
| R1 | `counter` | 8-bit counter, synchronous active-high reset with priority over enable | registers, reset priority, adder |
| R2 | `alu` | 16-bit ALU, registered result, no reset | every `comb` lowering, signed compare, shifts |
| R3 | `fifo` | 16 × 8 synchronous FIFO, flop memory | memory → flops, full/empty logic |
| R4 | `uart` | 8N1 UART TX and RX state machines, two submodules | case → mux, FSMs, asynchronous reset, hierarchy |
| R5 | `rv32_exec` | RV32I OP / OP-IMM / LUI datapath with a 32 × 32 register file | parameters, `generate`, register file, hierarchy |

Each design's exact behaviour is specified in the header comment of its top
module.

## Layout

```text
designs/R<n>/
  rtl/*.sv      the design (synthesizable SystemVerilog)
  tb/tb.sv      self-checking testbench
  config.toml   top module, clock, clock period, reset kind and polarity
```

## Running

Requires Verilator 5 (`--binary` and `--timing`).

```bash
make -C designs sim          # lint, build and run all five
make -C designs sim-R4       # one design
make -C designs sim SEED=7   # another seed
make -C designs sim CYCLES=100000   # at least this many cycles per design
```

`make lint` lints each design's RTL on its own with `verilator -Wall`. The
build fails on any warning.

## Testbenches

Each testbench drives fixed-seed random stimulus (`+seed=<n>`, default 1),
checks every cycle against an independent reference model written in the
testbench, and fails with `$fatal` on the first mismatch. The models are
written differently from the RTL (integer arithmetic, queues), so the same
mistake is unlikely in both.

## Traces

Each run writes `build/R<n>/trace.txt`, one line per clock cycle:

```text
<cycle> <port>=<hex> <port>=<hex> ...
```

Inputs are the values sampled at that cycle's rising edge, and outputs are the
values just after it. Gate G1 compares this trace, produced by Verilator on the
original RTL, with the trace from simulating the imported IR on the same
stimulus.

## Licence

All five designs and testbenches were written for this project and are under
the project's licence (Apache-2.0). No third-party RTL is included.
