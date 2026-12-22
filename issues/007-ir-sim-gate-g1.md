# 007: Build an IR cycle simulator and the G1 co-simulation gate

- **Milestone:** M1: First GDSII (open PDK)
- **Labels:** `verification`, `ci`
- **Depends on:** #005 `process-lowering`, #006 `memory-import`
- **References:** `docs/plans/gdsii_flow_workplan.md F-7, section 4`

## Context

The first proof that import preserves behaviour.

## Scope

- [x] Add `tools/irsim`: a cycle stepper over `comb::eval` and the `seq` semantics.
- [x] Co-simulate it against Verilator on the original RTL with random stimulus, 10^5 cycles per design.
- [x] Add the `G1` CI job.

## Acceptance criteria

- [x] G1 passes for R1–R5.

## What this unlocks

Synthesis work on a design may start once that design passes G1.
