# 018: Map combinational logic through ABC and import the result into `netlist`

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `mapping`
- **Depends on:** #017 `liberty-reader`, #014 `aiger-io`
- **References:** `docs/plans/gdsii_flow_workplan.md M-1`

## Context

The first flow delegates combinational mapping.

## Scope

- [ ] Cut the registers out as pseudo-inputs and pseudo-outputs.
- [ ] Run `abc -c "read_lib; strash; dch; map; topo; write_blif"`.
- [ ] Import the BLIF result as `netlist.cell` ops.

## Acceptance criteria

- [ ] R1–R5 map with no `dont_use` cells.

## What this unlocks

A mapped netlist exists.
