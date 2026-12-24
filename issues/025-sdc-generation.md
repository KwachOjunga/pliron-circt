# 025: Generate SDC from `seq` clock information

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `flow`, `timing`
- **Depends on:** #023 `gate-g3`, #024 `toolchain-pin`
- **References:** `docs/plans/gdsii_flow_workplan.md P-1`

## Context

The project emitted no timing constraints before this.

## Scope

- [x] Create one clock per `!seq.clock` port, with the period from the design config.
- [x] Set I/O delays.
- [x] Set a false path on async resets.

## Acceptance criteria

- [x] OpenSTA reads the SDC with no warnings.

## What this unlocks

Timing-driven place and route.
