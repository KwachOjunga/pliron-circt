# 025: Map `seq` registers to library flops in-house

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `mapping`, `seq`
- **Depends on:** #023 `liberty-reader`, #007 `seq-contract`
- **References:** `docs/plans/gdsii_flow_workplan.md M-2`

## Context

Reset style is lost in AIGER, so this project maps registers itself.

## Scope

- [ ] Choose the flop cell by edge, reset kind and polarity.
- [ ] Implement a sync reset as a mux in front of a plain DFF.
- [ ] Insert an inverter when the reset polarity does not match any available cell.

## Acceptance criteria

- [ ] Every register in R1–R5 maps to a cell with the same reset behaviour (proved by G3).

## What this unlocks

A fully sequential netlist.
