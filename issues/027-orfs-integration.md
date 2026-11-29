# 027: Integrate with OpenROAD-flow-scripts using our netlist

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `flow`
- **Depends on:** #026 `sdc-generation`, #025 `toolchain-pin`
- **References:** `docs/plans/gdsii_flow_workplan.md P-2`

## Context

ORFS must skip its Yosys synthesis step and use our netlist.

## Scope

- [ ] Add a per-design `config.mk` that uses ORFS's external-netlist input, or a minimal patch to its synthesis step that copies our netlist.

## Acceptance criteria

- [ ] R1 runs from floorplan to final.

## What this unlocks

The first layout.
