# 018: Read a Liberty subset into `netlist.cell_def`

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `netlist`, `interop`
- **Depends on:** #017 `netlist-dialect`, #014 `verification-tools`
- **References:** `docs/plans/gdsii_flow_workplan.md N-2`

## Context

Cells, pins, `function`, `ff` groups, `area` and `dont_use`.

## Scope

- [x] Write the parser, and turn each `function` string into a `synth` function region.

## Acceptance criteria

- [x] Every `sky130_fd_sc_hd` cell loads.
- [x] Each cell's function region matches an independent truth-table evaluation of its `function` string.

## What this unlocks

Mapping (ABC or in-house) and the internal equivalence check.
