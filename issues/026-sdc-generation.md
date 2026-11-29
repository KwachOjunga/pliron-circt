# 026: Generate SDC from `seq` clock information

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `flow`, `timing`
- **Depends on:** #024 `gate-g3`, #025 `toolchain-pin`
- **References:** `docs/plans/gdsii_flow_workplan.md P-1`

## Context

The project emits no timing constraints yet.

## Scope

- [ ] Create one clock per `!seq.clock` port, with the period from the design config.
- [ ] Set I/O delays.
- [ ] Set a false path on async resets.

## Acceptance criteria

- [ ] OpenSTA reads the SDC with no warnings.

## What this unlocks

Timing-driven place and route.
