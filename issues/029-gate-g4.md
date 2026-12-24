# 029: G4: signoff with DRC, LVS, antenna and density checks

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `verification`, `flow`, `ci`
- **Depends on:** #028 `timing-closure`
- **References:** `docs/plans/gdsii_flow_workplan.md P-5`

## Context

Prove the layout is manufacturable and matches the netlist.

## Scope

- [x] KLayout and Magic DRC; Netgen LVS of the GDS against our netlist; antenna.
- [x] Density: the maximum of each layer. Fill, for the minimum, needs a layout of 700 um, so it
  belongs to the chip that contains the block (see `docs/testing.md`).

## Acceptance criteria

- [x] 0 DRC violations, LVS clean and 0 antenna violations for R1–R5.

## What this unlocks

Releasable GDSII.
