# 028: Close timing at every sky130 corner

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `flow`, `timing`
- **Depends on:** #027 `floorplan-pdn`
- **References:** `docs/plans/gdsii_flow_workplan.md P-4`

## Context

Setup and hold must be met after CTS and routing.

## Scope

- [ ] Enable ORFS repair steps; tune the clock period per design.

## Acceptance criteria

- [ ] WNS ≥ 0 and hold slack ≥ 0 at every corner for R1–R4; R5 at a relaxed period.

## What this unlocks

Signoff.
