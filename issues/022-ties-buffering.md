# 022: Add tie cells, constant outputs and basic fanout buffering

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `mapping`
- **Depends on:** #020 `abc-bridge`, #021 `register-mapping`
- **References:** `docs/plans/gdsii_flow_workplan.md M-3`

## Context

The netlist must be fully mapped before handoff.

## Scope

- [ ] Map constants to tie cells.
- [ ] Buffer nets whose fanout exceeds N.

## Acceptance criteria

- [ ] The fully-mapped check passes on R1–R5.

## What this unlocks

Emission.
