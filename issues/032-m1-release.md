# 032: Make the flow one command per design and reproducible (M1 definition of done)

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `flow`, `release`
- **Depends on:** #031 `gate-level-sim`
- **References:** `docs/plans/gdsii_flow_workplan.md P-7, section 6`

## Context

Close the first milestone.

## Scope

- [ ] `make -C designs/R<n> gds` produces the GDSII, netlist, SDC, reports and the equivalence proofs in `out/`.
- [ ] Document the known limitations.

## Acceptance criteria

- [ ] Every item in the GDS plan's definition of done is checked.

## What this unlocks

Milestone M1 is complete. M2 and M3 start from here.
